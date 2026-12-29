//! Endless-feeling *Mirror's Edge Catalyst* / *PARKOUR Reborn*-inspired futuristic megacity.
//!
//! 100% clean-room procedural architecture (~2.2 km playable core + 360° distant megalopolis
//! horizon rendered by `shore::build_reborn`):
//! - Five distinct sculpted architectural archetypes (ZERO uniform cube grids or cyan roof-ring spam):
//!   1. **Terraced Modernist Podiums** (`Skyline Heights`): stepped white terraces, warm timber/stone
//!      sky-plazas, glass balustrades, lush rooftop gardens.
//!   2. **Chamfered / Twin-Fin Glass Supertalls** (`Glass Spire Core`): cobalt & silver curtain-wall
//!      towers (`65–190 m`) with recessed sky-lobbies, cantilevered skydecks & asymmetric white fins.
//!   3. **Canyon Transit & Billboard Towers** (`Billboard Canyon` / `Omni Transit Hub`): vertical
//!      skyscraper corridors lined with angled Wallrun Billboards, steel lattice Trusses, yellow climb
//!      pipes, elevated Monorail viaducts, and integrated glass rooftop Monorail Stations.
//!   4. **Helios Research Towers** (`Helios Research`): stepped white-and-amber/warm-metal futuristic
//!      towers with spinning rooftop architectural wind turbines and glass skybridges.
//!   5. **Sunlit White-Marble Glass Atriums** (12+ across the city): double-height walk-through
//!      lobbies with sliding glass doors and smashable upper glass exit panes.
//! - Soaring **308 m+ Helios Apex Spire** at `(0, 0)` with 7 climbable setback tiers.
//! - 4 multi-level elevated Monorail lines (`12` lethal, roof-rideable articulated 3-car trains).
//! - 6 distinct districts, 8 bot-verified Reborn Time Trials, 2 Races, and 3 Missions.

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
    Billboard, Door, DoorKind, Features, LandingMat, Pad, Part, Role, Solid, Surface, SwingBar,
    Truss, Zipline,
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

    /// Clean, sculpted modernist tower — NO cyan roof-ring spam!
    /// Uses stark white concrete, brushed titanium/metal coping, cobalt/silver reflective glass,
    /// optional warm wood/marble sky-deck inlays, asymmetric fins, and stepped setbacks.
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
        let plinth = (roof * 0.22).clamp(5.0, 9.5);
        // Stark-white monolithic podium base.
        self.box_tinted(
            Vec3::new(lo.x, 0.0, lo.y),
            Vec3::new(hi.x, plinth, hi.y),
            Surface::White,
            Role::Building,
            0.96,
        );
        // Primary architectural shaft.
        let shaft_surf = if glass_heavy { Surface::FacadeGlass } else { Surface::White };
        let shaft_tint = if glass_heavy { 0.14 + r.f() * 0.24 } else { 0.94 };
        self.box_tinted(
            Vec3::new(lo.x, plinth - 0.1, lo.y),
            Vec3::new(hi.x, roof - 0.52, hi.y),
            shaft_surf,
            Role::Building,
            shaft_tint,
        );
        // Clean crisp white concrete roof slab + dark brushed titanium reveal (NO neon cyan outline!).
        self.box_tinted(
            Vec3::new(lo.x - 0.16, roof - 0.52, lo.y - 0.16),
            Vec3::new(hi.x + 0.16, roof, hi.y + 0.16),
            Surface::White,
            Role::Building,
            0.98,
        );
        self.box_tinted(
            Vec3::new(lo.x - 0.20, roof - 0.68, lo.y - 0.20),
            Vec3::new(hi.x + 0.20, roof - 0.52, hi.y + 0.20),
            Surface::Metal,
            Role::Decor,
            0.42,
        );

        // Recessed glass curtain-wall bays on stark-white towers for deep sunlit parallax.
        if !glass_heavy && half.min_element() > 10.0 {
            let inset = 0.08;
            self.box_tinted(
                Vec3::new(lo.x + 2.6, plinth + 0.6, lo.y - inset),
                Vec3::new(hi.x - 2.6, roof - 1.5, hi.y + inset),
                Surface::FacadeGlass,
                Role::Decor,
                0.20,
            );
            self.box_tinted(
                Vec3::new(lo.x - inset, plinth + 0.6, lo.y + 2.6),
                Vec3::new(hi.x + inset, roof - 1.5, hi.y - 2.6),
                Surface::FacadeGlass,
                Role::Decor,
                0.20,
            );
        }

        // District-authentic architectural details.
        match district {
            District::Starter if crown_h < 1.0 && half.min_element() > 11.0 => {
                // Warm timber/stone sky-plaza inlay on sunlit starter terraces.
                self.box_tinted(
                    Vec3::new(lo.x + 2.8, roof + 0.005, lo.y + 2.8),
                    Vec3::new(center.x - 1.5, roof + 0.04, center.y - 1.5),
                    Surface::Wood,
                    Role::Decor,
                    0.42,
                );
            }
            District::Construction if crown_h < 1.0 && half.min_element() > 12.0 => {
                // Helios white-and-amber crown band + spinning architectural wind turbine.
                self.box_tinted(
                    Vec3::new(lo.x - 0.14, roof - 2.2, lo.y - 0.14),
                    Vec3::new(hi.x + 0.14, roof - 1.75, hi.y + 0.14),
                    Surface::NeonAmber,
                    Role::Decor,
                    0.85,
                );
                if r.chance(0.55) {
                    let mast = Vec3::new(center.x + half.x * 0.42, roof, center.y - half.y * 0.42);
                    self.solids.push(
                        Solid::cylinder(mast + Vec3::Y * 4.2, 0.24, 4.2, Surface::White, Role::Prop)
                            .tinted(0.98),
                    );
                    self.fans.push(Fan { pos: mast + Vec3::Y * 8.6, radius: r.range(2.4, 3.4), updraft: false });
                }
            }
            _ => {}
        }

        // Optional sculpted setback crown / asymmetric fin for dramatic skyline silhouettes.
        if crown_h > 6.0 && half.min_element() > 10.5 {
            let ch = half * r.range(0.50, 0.66);
            let off = Vec2::new(r.range(-0.18, 0.18), r.range(-0.18, 0.18)) * half;
            let cc = center + off;
            let top = roof + crown_h;
            let c_surf = if glass_heavy { Surface::White } else { Surface::FacadeGlass };
            let c_tint = if glass_heavy { 0.96 } else { 0.18 + r.f() * 0.18 };
            self.box_tinted(
                Vec3::new(cc.x - ch.x, roof - 0.2, cc.y - ch.y),
                Vec3::new(cc.x + ch.x, top - 0.5, cc.y + ch.y),
                c_surf,
                Role::Building,
                c_tint,
            );
            self.box_tinted(
                Vec3::new(cc.x - ch.x - 0.18, top - 0.5, cc.y - ch.y - 0.18),
                Vec3::new(cc.x + ch.x + 0.18, top, cc.y + ch.y + 0.18),
                Surface::White,
                Role::Building,
                0.98,
            );
            // Asymmetric vertical white architectural fin.
            self.box_tinted(
                Vec3::new(cc.x + ch.x - 0.55, roof, cc.y - ch.y + 1.2),
                Vec3::new(cc.x + ch.x + 0.40, top + crown_h * 0.24, cc.y + ch.y - 1.2),
                Surface::White,
                Role::Decor,
                0.98,
            );
            if district == District::Construction {
                self.box_mm(
                    Vec3::new(cc.x + ch.x + 0.36, top - 1.0, cc.y - ch.y + 1.8),
                    Vec3::new(cc.x + ch.x + 0.50, top + crown_h * 0.20, cc.y + ch.y - 1.8),
                    Surface::NeonAmber,
                    Role::Decor,
                );
            }
        }

        self.register_building(block, district, lo, hi, roof)
    }

    /// Minimalist sunlit sky-garden planter on a white roof terrace.
    fn sky_garden(&mut self, center: Vec2, half: Vec2, y: f32, with_tree: bool) {
        let lo = center - half;
        let hi = center + half;
        self.box_tinted(
            Vec3::new(lo.x, y, lo.y),
            Vec3::new(hi.x, y + 0.52, hi.y),
            Surface::Marble,
            Role::Prop,
            0.08,
        );
        self.box_mm(
            Vec3::new(lo.x + 0.35, y + 0.48, lo.y + 0.35),
            Vec3::new(hi.x - 0.35, y + 0.58, hi.y - 0.35),
            Surface::Grass,
            Role::Decor,
        );
        self.box_mm(
            Vec3::new(lo.x, y + 0.52, hi.y - 0.08),
            Vec3::new(hi.x, y + 1.15, hi.y),
            Surface::Pane,
            Role::Decor,
        );
        if with_tree {
            self.solids.push(
                Solid::cylinder(Vec3::new(center.x, y + 1.85, center.y), 0.11, 1.35, Surface::Wood, Role::Prop)
                    .tinted(0.35),
            );
            self.trees.push(Tree { pos: Vec3::new(center.x, y + 0.56, center.y), size: 0.94 });
        }
    }

    /// Vivid crimson Runner's Vision rooftop jump board.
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

    /// Clean glass skybridge connecting two platforms smoothly (minimal cyan only on recessed underside).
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
        self.solids.push(
            Solid::block(mid - Vec3::Y * 0.42, Vec3::new(len * 0.5, 0.10, half_w * 0.72), Surface::Metal, Role::Decor)
                .rotated(rot),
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

    /// Horizontal crimson Swing Bar suspended across a canyon gap.
    fn add_swing_bar(&mut self, pos: Vec3, axis: Vec3, half_len: f32) {
        let axis = Vec3::new(axis.x, 0.0, axis.z).normalize_or(Vec3::X);
        self.bars.push(SwingBar { pos, axis, half_len });
        let rot = Quat::from_rotation_arc(Vec3::Y, axis);
        self.solids.push(
            Solid::cylinder(pos, 0.065, half_len, Surface::RunnerRed, Role::Decor).rotated(rot),
        );
        for s in [-1.0f32, 1.0] {
            let end = pos + axis * s * (half_len + 0.08);
            self.solids.push(Solid::block(end, Vec3::new(0.14, 0.16, 0.14), Surface::Metal, Role::Decor));
            self.solids.push(Solid::cylinder(end + Vec3::Y * 1.8, 0.04, 1.8, Surface::White, Role::Decor));
        }
    }

    /// Runner's Vision Wallrun Billboard hung cleanly alongside a canyon jump.
    fn add_wallrun_billboard(&mut self, pos: Vec3, normal: Vec3, half_w: f32, half_h: f32) {
        let n = Vec3::new(normal.x, 0.0, normal.z).normalize_or(Vec3::X);
        self.billboards.push(Billboard { pos, normal: n, half_width: half_w, half_height: half_h });
        let along = Vec3::new(-n.z, 0.0, n.x);
        let rot = Quat::from_rotation_y(f32::atan2(-along.z, along.x));
        self.solids.push(
            Solid::block(pos - n * 0.18, Vec3::new(half_w, half_h, 0.18), Surface::White, Role::Route)
                .rotated(rot),
        );
        self.solids.push(
            Solid::block(pos + n * 0.02, Vec3::new(half_w - 0.2, 0.36, 0.03), Surface::RunnerOrange, Role::Decor)
                .rotated(rot),
        );
        self.solids.push(
            Solid::block(pos + n * 0.02 + Vec3::Y * (half_h - 0.22), Vec3::new(half_w, 0.10, 0.05), Surface::RunnerRed, Role::Decor)
                .rotated(rot),
        );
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

    /// Climbable industrial steel lattice Truss OR yellow Reborn vertical pipe.
    fn add_truss(&mut self, base: Vec3, height: f32, normal: Vec3, half_width: f32, pipe: bool) {
        self.trusses.push(Truss { base, height, normal, half_width, pipe });
    }

    /// Signature climbable multi-tier Tall Skyscraper with exterior steel lattice Trusses / yellow pipes
    /// AND a dedicated bot-verified vertical climb Course (`Leg::Truss`).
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
        salt: u64,
    ) {
        let mut r = self.rng(center.x as i64, center.y as i64, salt);
        let mid_roof = (roof * 0.48).round();
        let b0 = self.sculpted_tower((0, 0), district, center, half, mid_roof, glass_heavy, 0.0, &mut r);
        let top_half = (half * 0.72).max(Vec2::splat(7.5));
        let b1 = self.sculpted_tower((0, 0), district, center, top_half, roof, !glass_heavy, 0.0, &mut r);
        self.sky_garden(center, (top_half * 0.45).min(Vec2::splat(4.0)), roof, true);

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

        // Raised interior slab strictly above ground deck (0.20) and asphalt lanes (0.22),
        // finished in pale architectural terrazzo (NOT glossy black granite or road z-fight!).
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
        // 4 thin perimeter architectural mid-spandrel strips (NEVER solid slabs filling the hollow atrium!).
        let bt = 0.35;
        for (x0, x1, z0, z1) in [
            (lo.x - 0.12, hi.x + 0.12, lo.y - 0.12, lo.y + bt),
            (lo.x - 0.12, hi.x + 0.12, hi.y - bt, hi.y + 0.12),
            (lo.x - 0.12, lo.x + bt, lo.y + bt, hi.y - bt),
            (hi.x - bt, hi.x + 0.12, lo.y + bt, hi.y - bt),
        ] {
            self.solids.push(Solid {
                part: Part::Shell(k),
                ..Solid::from_min_max(Vec3::new(x0, mid_y - 0.35, z0), Vec3::new(x1, mid_y + 0.25, z1), Surface::White, Role::Decor).tinted(0.98)
            });
        }

        let p_w = 1.6;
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
            let out_z0 = side_z + normal_z * 0.06;
            let out_z1 = side_z + normal_z * 2.4;
            let (za, zb) = (out_z0.min(out_z1), out_z0.max(out_z1));
            self.solids.push(Solid {
                part: Part::Shell(k),
                ..Solid::from_min_max(Vec3::new(center.x - door_hw - 1.2, base_y + door_h + 0.08, za), Vec3::new(center.x + door_hw + 1.2, base_y + door_h + 0.30, zb), Surface::White, Role::Decor)
            });
            // Smooth pale-concrete threshold step bridging ground plaza (0.20) up to raised interior floor (0.48).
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

        for gx in [-0.45f32, 0.45] {
            for gz in [-0.45f32, 0.45] {
                let lx = center.x + half.x * gx;
                let lz = center.y + half.y * gz;
                let ly = base_y + 5.6;
                self.solids.push(Solid {
                    part: Part::Inside(k),
                    ..Solid::from_min_max(Vec3::new(lx - 1.6, ly, lz - 0.18), Vec3::new(lx + 1.6, ly + 0.08, lz + 0.18), Surface::Lamp, Role::Decor).tinted(0.65)
                });
                lamps.push(Lamp { pos: Vec3::new(lx, ly - 0.2, lz), cool: 0.65, reach: 14.0 });
            }
        }
        self.solids.push(Solid {
            part: Part::Inside(k),
            ..Solid::from_min_max(Vec3::new(center.x + 3.8, base_y, center.y - 1.6), Vec3::new(center.x + 5.2, base_y + 1.02, center.y + 1.6), Surface::White, Role::Prop)
        });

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

    /// Sleek elevated glass Monorail Station platform flanking a guideway so runners can leap onto train roofs!
    fn monorail_station(&mut self, center: Vec3, along_x: bool) {
        let half = if along_x { Vec3::new(22.0, 0.35, 4.2) } else { Vec3::new(4.2, 0.35, 22.0) };
        let side = if along_x { Vec3::Z } else { Vec3::X };
        let platform = center + side * 6.4 + Vec3::Y * 2.55;
        self.solids.push(Solid::block(platform, half, Surface::Marble, Role::Route).tinted(0.68));
        // Overhead sleek canopy wing + crisp glass screen.
        self.solids.push(
            Solid::block(platform + Vec3::Y * 3.8, Vec3::new(half.x * 0.85, 0.16, half.z * 0.85), Surface::White, Role::Decor)
                .tinted(0.98),
        );
        self.solids.push(
            Solid::block(platform + side * (half.z - 0.15) + Vec3::Y * 1.9, Vec3::new(if along_x { half.x * 0.85 } else { 0.06 }, 1.9, if along_x { 0.06 } else { half.z * 0.85 }), Surface::Pane, Role::Prop),
        );
        // Crimson edge warning strip facing the moving train track.
        let warn_h = if along_x { Vec3::new(half.x, 0.04, 0.25) } else { Vec3::new(0.25, 0.04, half.z) };
        self.solids.push(
            Solid::block(platform - side * (half.z - 0.3) + Vec3::Y * 0.37, warn_h, Surface::RunnerRed, Role::Decor),
        );
    }

    /// 4 multi-level elevated Monorail viaducts spanning `-1040..+1040` with 12 lethal, roof-rideable
    /// articulated 3-car trains and integrated rooftop Monorail Stations.
    fn build_monorail(&mut self) {
        let lines: [(Vec3, Vec3, f32); 4] = [
            // East-West sky-line across Skyline Heights (34 m, visible right from spawn!)
            (Vec3::new(-1040.0, 34.0, 215.0), Vec3::new(1040.0, 34.0, 215.0), 34.0),
            // East-West northern express (44 m)
            (Vec3::new(-1040.0, 44.0, -250.0), Vec3::new(1040.0, 44.0, -250.0), 38.0),
            // North-South Omni Transit viaduct (38 m)
            (Vec3::new(-250.0, 38.0, -1040.0), Vec3::new(-250.0, 38.0, 1040.0), 36.0),
            // North-South Glass Spire Core viaduct (48 m)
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
            // Glass rooftop stations at strategic crossings.
            for frac in [0.34f32, 0.66] {
                self.monorail_station(a.lerp(b, frac), along_x);
            }
            // 3 sleek articulated 3-car trains per line = 12 trains total!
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

    /// Soaring 308 m+ **Helios Apex Spire** at `(0, 0)` — 7 sculpted climbable setback tiers
    /// culminating in a panoramic summit sky-garden and 335 m antenna needle.
    fn build_apex_spire(&mut self) -> Vec<usize> {
        let mut tiers = Vec::new();
        self.box_tinted(Vec3::new(-98.0, -0.4, -98.0), Vec3::new(98.0, 0.35, 98.0), Surface::Marble, Role::Ground, 0.68);
        for sx in [-1.0f32, 1.0] {
            self.box_mm(Vec3::new(sx * 60.0 - 16.0, 0.20, -52.0), Vec3::new(sx * 60.0 + 16.0, 0.36, 52.0), Surface::Water, Role::Decor);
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
            // Architectural corner fins (warm Helios amber on glass tiers, brushed white on concrete tiers).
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
        // Summit sky-garden + 335 m sculptural spire needle.
        self.sky_garden(Vec2::ZERO, Vec2::splat(3.5), 308.0, true);
        self.solids.push(Solid::cylinder(Vec3::new(0.0, 321.5, 0.0), 0.36, 13.5, Surface::White, Role::Decor));
        self.solids.push(Solid::cylinder(Vec3::new(0.0, 336.0, 0.0), 0.16, 1.5, Surface::NeonAmber, Role::Decor));
        tiers
    }

    /// Build all 8 dedicated bot-verified Reborn Time Trials, plus 2 Races & 3 Missions!
    fn build_hero_routes(&mut self, apex_tiers: &[usize]) {
        // --- 1. SKYLINE HEIGHTS FLOW (Novice — Starter) ---
        let z0 = self.sculpted_tower((8, 12), District::Starter, Vec2::new(-32.0, 340.0), Vec2::new(14.0, 14.0), 22.0, false, 0.0, &mut self.rng(1, 1, 701));
        let z1 = self.sculpted_tower((9, 12), District::Starter, Vec2::new(4.0, 340.0), Vec2::new(14.0, 14.0), 22.0, true, 0.0, &mut self.rng(1, 2, 701));
        let z2 = self.sculpted_tower((9, 12), District::Starter, Vec2::new(40.0, 340.0), Vec2::new(14.0, 14.0), 23.0, false, 0.0, &mut self.rng(1, 3, 701));
        let z3 = self.sculpted_tower((9, 11), District::Starter, Vec2::new(40.0, 304.0), Vec2::new(14.0, 14.0), 23.0, true, 0.0, &mut self.rng(1, 4, 701));
        let z4 = self.sculpted_tower((8, 11), District::Starter, Vec2::new(4.0, 304.0), Vec2::new(14.0, 14.0), 24.0, false, 0.0, &mut self.rng(1, 5, 701));
        self.sky_garden(Vec2::new(-32.0, 349.0), Vec2::new(5.5, 3.0), 22.0, true);
        self.sky_garden(Vec2::new(4.0, 349.0), Vec2::new(5.0, 3.0), 22.0, true);
        self.sky_garden(Vec2::new(40.0, 349.0), Vec2::new(5.0, 3.0), 23.0, true);
        self.sky_garden(Vec2::new(4.0, 295.0), Vec2::new(5.5, 3.0), 24.0, true);
        self.runner_jump_board(Vec3::new(-18.6, 22.0, 340.0), Vec3::X);
        self.vault_rail(Vec3::new(4.0, 22.0, 340.0), Vec3::Z, 3.5);
        self.runner_jump_board(Vec3::new(17.4, 22.0, 340.0), Vec3::X);
        self.glass_skybridge(Vec3::new(40.0, 23.0, 326.0), Vec3::new(40.0, 23.0, 318.0), 2.4);
        self.runner_jump_board(Vec3::new(26.6, 23.0, 304.0), Vec3::NEG_X);
        self.add_swing_bar(Vec3::new(-14.0, 26.5, 304.0), Vec3::Z, 2.8);
        self.add_wallrun_billboard(Vec3::new(-14.0, 25.0, 325.0), Vec3::Z, 6.0, 2.6);
        // Showcase steel Truss right on the south facade of z0 (clear of route waypoints!).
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
        self.add_course("Skyline Heights Flow", "Sunlit terraced white roofs, sky-gardens, crimson jump boards and glass skybridge", Level::Novice, Kit::None, District::Starter, zephyr_gates, zephyr_path);

        // --- 2. GLASS ATRIUM RUSH (Novice — Starter, ZERO bounce pads!) ---
        let a_in = self.glass_atrium_building((8, 11), District::Starter, Vec2::new(-32.0, 286.0), Vec2::new(14.0, 14.0), 0.48, 22.0);
        let a_out = self.sculpted_tower((8, 10), District::Starter, Vec2::new(-32.0, 248.0), Vec2::new(14.0, 14.0), 18.0, true, 0.0, &mut self.rng(2, 1, 702));
        let _a_south = self.glass_atrium_building((8, 12), District::Starter, Vec2::new(-32.0, 378.0), Vec2::new(14.0, 13.0), 0.48, 22.0);
        self.glass_skybridge(Vec3::new(-32.0, 22.0, 326.0), Vec3::new(-32.0, 22.0, 300.0), 2.8);
        // Steel Truss ascending outside the north facade of Glass Atrium up to the transit deck!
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
        self.add_course("Glass Atrium Rush", "Run through sunlit terrazzo atrium sliding doors and climb the steel Truss onto the transit deck", Level::Novice, Kit::None, District::Starter, atrium_gates, atrium_path);

        // --- 3. TRUSS TOWER CLIMB (Novice — Omni Transit Hub, `Leg::Truss`!) ---
        let tr0 = self.sculpted_tower((-4, 5), District::Industrial, Vec2::new(-440.0, 460.0), Vec2::new(14.0, 14.0), 16.0, false, 0.0, &mut self.rng(3, 9, 703));
        let tr1 = self.sculpted_tower((-4, 4), District::Industrial, Vec2::new(-440.0, 424.0), Vec2::new(14.0, 14.0), 28.0, true, 0.0, &mut self.rng(3, 10, 703));
        let tr2 = self.sculpted_tower((-4, 4), District::Industrial, Vec2::new(-440.0, 388.0), Vec2::new(14.0, 14.0), 40.0, false, 0.0, &mut self.rng(3, 11, 703));
        // Steel lattice Truss on tr1 south face (`z = 438.1`) + yellow Reborn pipe on tr2 south face (`z = 402.1`).
        self.add_truss(Vec3::new(-440.0, 16.0, 438.05), 12.1, Vec3::Z, 0.62, false);
        self.add_truss(Vec3::new(-440.0, 28.0, 402.05), 12.1, Vec3::Z, 0.56, true);
        // Glass bridge decks leading straight to the base of each climbable truss/pipe.
        self.glass_skybridge(Vec3::new(-440.0, 16.0, 446.0), Vec3::new(-440.0, 16.0, 438.2), 2.5);
        self.glass_skybridge(Vec3::new(-440.0, 28.0, 410.0), Vec3::new(-440.0, 28.0, 402.2), 2.5);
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
        let s0 = self.sculpted_tower((11, 9), District::Downtown, Vec2::new(280.0, 40.0), Vec2::new(15.0, 14.0), 48.0, true, 0.0, &mut self.rng(3, 1, 703));
        let s1 = self.sculpted_tower((11, 8), District::Downtown, Vec2::new(280.0, -4.0), Vec2::new(15.0, 14.0), 48.0, false, 0.0, &mut self.rng(3, 2, 703));
        let s2 = self.sculpted_tower((11, 8), District::Downtown, Vec2::new(280.0, -48.0), Vec2::new(15.0, 14.0), 48.0, true, 0.0, &mut self.rng(3, 3, 703));
        let s3 = self.sculpted_tower((11, 7), District::Downtown, Vec2::new(280.0, -92.0), Vec2::new(15.0, 14.0), 48.0, false, 0.0, &mut self.rng(3, 4, 703));
        for z_bar in [18.0f32, -26.0, -70.0] {
            self.runner_jump_board(Vec3::new(280.0, 48.0, z_bar + 8.6), Vec3::NEG_Z);
            self.add_swing_bar(Vec3::new(280.0, 51.0, z_bar + 3.0), Vec3::X, 3.4);
        }
        let swing_path = vec![
            Waypoint::new(Vec3::new(280.0, 48.0, 48.0), Leg::Run),
            Waypoint::new(Vec3::new(280.0, 48.0, 28.0), Leg::Run),
            Waypoint::new(Vec3::new(280.0, 48.0, 6.0), Leg::SwingBar),
            Waypoint::new(Vec3::new(280.0, 48.0, -16.0), Leg::Run),
            Waypoint::new(Vec3::new(280.0, 48.0, -38.0), Leg::SwingBar),
            Waypoint::new(Vec3::new(280.0, 48.0, -60.0), Leg::Run),
            Waypoint::new(Vec3::new(280.0, 48.0, -82.0), Leg::SwingBar),
            Waypoint::new(Vec3::new(280.0, 48.0, -98.0), Leg::Run),
        ];
        let swing_gates = vec![
            Vec3::new(280.0, 48.0, 38.0),
            Vec3::new(280.0, 48.0, -4.0),
            Vec3::new(280.0, 48.0, -48.0),
            Vec3::new(280.0, 48.0, -98.0),
        ];
        self.add_link(LinkKind::Jump, s0, s1, swing_path[1..=2].to_vec());
        self.add_link(LinkKind::Jump, s1, s2, swing_path[3..=4].to_vec());
        self.add_link(LinkKind::Jump, s2, s3, swing_path[5..=6].to_vec());
        self.add_course("Swing Canyon", "Chain crimson horizontal Swing Bars across gleaming cerulean glass tower canyons", Level::Intermediate, Kit::None, District::Downtown, swing_gates, swing_path);

        // --- 5. BILLBOARD CANYON RUN (Intermediate — Billboard Canyon) ---
        let p0 = self.sculpted_tower((14, 9), District::Midtown, Vec2::new(560.0, 60.0), Vec2::new(14.0, 14.0), 36.0, false, 0.0, &mut self.rng(4, 1, 704));
        let p1 = self.sculpted_tower((14, 9), District::Midtown, Vec2::new(560.0, 20.0), Vec2::new(14.0, 14.0), 36.0, true, 0.0, &mut self.rng(4, 2, 704));
        let p2 = self.sculpted_tower((14, 8), District::Midtown, Vec2::new(560.0, -20.0), Vec2::new(14.0, 14.0), 36.0, false, 0.0, &mut self.rng(4, 3, 704));
        let p3 = self.sculpted_tower((14, 8), District::Midtown, Vec2::new(560.0, -60.0), Vec2::new(14.0, 14.0), 36.0, true, 0.0, &mut self.rng(4, 4, 704));
        self.add_wallrun_billboard(Vec3::new(561.7, 38.2, 40.0), Vec3::NEG_X, 9.5, 2.8);
        self.add_wallrun_billboard(Vec3::new(558.3, 38.2, 0.0), Vec3::X, 9.5, 2.8);
        self.add_wallrun_billboard(Vec3::new(561.7, 38.2, -40.0), Vec3::NEG_X, 9.5, 2.8);
        self.slide_gate(Vec3::new(560.0, 36.0, 20.0), Vec3::X, 4.0);
        self.vault_rail(Vec3::new(560.0, 36.0, -20.0), Vec3::X, 4.0);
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
        self.add_course("Billboard Canyon Run", "Wallrun chained Runner's Vision facade billboards and slide under glass barriers", Level::Intermediate, Kit::None, District::Midtown, prism_gates, prism_path);

        // --- 6. OMNI TRANSIT LINE (Advanced — Omni Transit Hub) ---
        let t0 = self.sculpted_tower((5, 8), District::Industrial, Vec2::new(-320.0, -40.0), Vec2::new(15.0, 15.0), 46.0, false, 0.0, &mut self.rng(5, 1, 705));
        let t1 = self.sculpted_tower((5, 7), District::Industrial, Vec2::new(-320.0, -140.0), Vec2::new(15.0, 15.0), 34.0, true, 0.0, &mut self.rng(5, 2, 705));
        let t2 = self.sculpted_tower((5, 6), District::Industrial, Vec2::new(-320.0, -184.0), Vec2::new(15.0, 15.0), 34.0, false, 0.0, &mut self.rng(5, 3, 705));
        let t3 = self.sculpted_tower((5, 5), District::Construction, Vec2::new(-320.0, -240.0), Vec2::new(16.0, 16.0), 50.0, true, 0.0, &mut self.rng(5, 4, 705));
        self.add_zipline(Vec3::new(-320.0, 49.1, -56.0), Vec3::new(-320.0, 37.1, -128.0));
        self.add_swing_bar(Vec3::new(-320.0, 37.0, -159.0), Vec3::X, 3.4);
        // Zero bounce pads: skybridge + climbable yellow pipe up `t3`!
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

        // --- 7. HELIOS RESEARCH RUN (Advanced — Helios Research, ZERO bounce pads!) ---
        let h0 = self.sculpted_tower((2, -5), District::Construction, Vec2::new(80.0, -520.0), Vec2::new(16.0, 15.0), 42.0, false, 0.0, &mut self.rng(7, 1, 707));
        let h1 = self.sculpted_tower((3, -5), District::Construction, Vec2::new(126.0, -520.0), Vec2::new(16.0, 15.0), 42.0, true, 0.0, &mut self.rng(7, 2, 707));
        let h2 = self.sculpted_tower((4, -5), District::Construction, Vec2::new(178.0, -520.0), Vec2::new(16.0, 15.0), 58.0, false, 0.0, &mut self.rng(7, 3, 707));
        let h3 = self.sculpted_tower((5, -5), District::Construction, Vec2::new(236.0, -520.0), Vec2::new(16.0, 15.0), 58.0, true, 0.0, &mut self.rng(7, 4, 707));
        self.glass_skybridge(Vec3::new(96.0, 42.0, -520.0), Vec3::new(110.0, 42.0, -520.0), 2.4);
        self.glass_skybridge(Vec3::new(142.0, 42.0, -520.0), Vec3::new(162.0, 42.0, -520.0), 2.4);
        self.add_truss(Vec3::new(161.95, 42.0, -520.0), 16.15, Vec3::NEG_X, 0.62, false);
        self.add_swing_bar(Vec3::new(207.0, 61.0, -520.0), Vec3::Z, 3.4);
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

        // --- 8. HELIOS APEX ASCENT (Master — 308 m+ Helios Apex Spire, 100% Truss/Pipe Climb!) ---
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

        // --- Signature Multi-Tier Climbable Tall Skyscrapers (Tiers 1–4) ---
        self.build_climb_tower("Zephyr Atrium Tower", "Tier 1 Novice: 76 m climb over sunlit white terraces", Level::Novice, District::Starter, Vec2::new(145.0, 360.0), Vec2::new(18.0, 18.0), 76.0, false, 901);
        self.build_climb_tower("Cascade Terrace Tower", "Tier 1 Novice: 88 m stepped terrace climb", Level::Novice, District::Starter, Vec2::new(-165.0, 360.0), Vec2::new(18.0, 18.0), 88.0, true, 902);
        self.build_climb_tower("Prism Gallery Tower", "Tier 2 Intermediate: 132 m glass curtain-wall climb", Level::Intermediate, District::Midtown, Vec2::new(430.0, 340.0), Vec2::new(20.0, 20.0), 132.0, true, 903);
        self.build_climb_tower("Omni Transit Spire", "Tier 2 Intermediate: 154 m transit hub vertical ascent", Level::Intermediate, District::Industrial, Vec2::new(-440.0, -390.0), Vec2::new(20.0, 20.0), 154.0, false, 904);
        self.build_climb_tower("Aegis Vault Tower", "Tier 3 Advanced: 196 m high-altitude steel climb", Level::Advanced, District::Downtown, Vec2::new(410.0, -360.0), Vec2::new(21.0, 21.0), 196.0, true, 905);
        self.build_climb_tower("Cerulean Atrium Spire", "Tier 3 Advanced: 226 m glass megatower climb", Level::Advanced, District::Downtown, Vec2::new(165.0, 120.0), Vec2::new(21.0, 21.0), 226.0, true, 906);
        self.build_climb_tower("Solstice Megatower", "Tier 4 Master: 282 m flagship climb above Helios Research", Level::Master, District::Construction, Vec2::new(-140.0, -490.0), Vec2::new(22.0, 22.0), 282.0, false, 907);

        // Races & Missions.
        for (c, name) in self.courses.iter().take(2).zip(["Skyline Grand Prix", "Glass City Sprint"]) {
            self.races.push(Course { name, ..c.clone() });
        }
        let m1_path = self.courses[0].path.clone();
        self.missions.push(Mission {
            name: "Glass Runner Delivery",
            blurb: "Carry data across Skyline Heights terraces without breaking stride",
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

    /// Populate the vast ~2.2 km sculpted megacity with varied spacing, districts, skybridges,
    /// Glass Atriums, Swing Bars, climbable steel Trusses, yellow pipes, wind turbines & stashes.
    fn populate_skyline(&mut self) {
        let deck = REBORN_HALF_EXTENT + 20.0; // 1120 m
        // Matte bright architectural white-concrete ground plaza (NOT shiny mirror Marble!).
        self.box_tinted(Vec3::new(-deck, -2.0, -deck), Vec3::new(deck, 0.20, deck), Surface::Sidewalk, Role::Ground, 0.86);
        // Scenic white coastal seawall rim on West bay side only.
        self.box_tinted(Vec3::new(-deck - 1.5, 0.2, -deck), Vec3::new(-deck + 1.2, 1.35, deck), Surface::White, Role::Prop, 0.98);

        // Reserved corridors for hero courses, Apex Spire, 7 climbable tall towers & elevated Monorails.
        let tower_zones: [(Vec2, f32); 7] = [
            (Vec2::new(145.0, 360.0), 46.0),
            (Vec2::new(-165.0, 360.0), 46.0),
            (Vec2::new(430.0, 340.0), 48.0),
            (Vec2::new(-440.0, -390.0), 48.0),
            (Vec2::new(410.0, -360.0), 50.0),
            (Vec2::new(165.0, 120.0), 50.0),
            (Vec2::new(-140.0, -490.0), 52.0),
        ];
        let reserved = |p: Vec2| -> bool {
            let zones: [(Vec2, Vec2); 8] = [
                (Vec2::new(-120.0, -120.0), Vec2::new(120.0, 120.0)),   // Helios Apex Spire
                (Vec2::new(-72.0, 224.0), Vec2::new(78.0, 412.0)),      // Skyline Heights & Atrium Rush
                (Vec2::new(-478.0, 355.0), Vec2::new(-402.0, 495.0)),   // Truss Tower Climb
                (Vec2::new(244.0, -125.0), Vec2::new(316.0, 78.0)),     // Swing Canyon
                (Vec2::new(524.0, -112.0), Vec2::new(598.0, 96.0)),     // Billboard Canyon Run
                (Vec2::new(-358.0, -280.0), Vec2::new(-282.0, -4.0)),   // Omni Transit Line
                (Vec2::new(45.0, -560.0), Vec2::new(275.0, -480.0)),    // Helios Research Run
                // Western bayfront open plaza
                (Vec2::new(-1120.0, -1120.0), Vec2::new(-1030.0, 1120.0)),
            ];
            zones.iter().any(|(lo, hi)| p.x > lo.x && p.x < hi.x && p.y > lo.y && p.y < hi.y)
                || tower_zones.iter().any(|(c, r)| p.distance(*c) < *r)
                || (p.y - 215.0).abs() < 26.0
                || (p.y + 250.0).abs() < 26.0
                || (p.x + 250.0).abs() < 26.0
                || (p.x - 250.0).abs() < 26.0
        };

        let district_of = |p: Vec2| -> District {
            if p.x.abs() < 140.0 && p.y.abs() < 140.0 {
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
        // Dense living futuristic megacity grid (`82 m` pitch spanning `-902..+902`, ZERO empty dead-zones!).
        for gx in -11..=11 {
            for gz in -11..=11 {
                let mut r = self.rng(gx as i64, gz as i64, 888);
                let cell = Vec2::new(gx as f32 * 82.0, gz as f32 * 82.0);
                if r.chance(0.03) {
                    continue;
                }
                let jitter = Vec2::new(r.range(-4.0, 4.0), r.range(-4.0, 4.0));
                let pos = cell + jitter;
                if pos.abs().max_element() > REBORN_HALF_EXTENT - 75.0 || reserved(pos) {
                    continue;
                }
                let dist = district_of(pos);
                let (hw, hd, roof) = match dist {
                    District::Starter => (r.range(16.0, 24.0), r.range(16.0, 24.0), r.range(18.0, 38.0)),
                    District::Downtown => (r.range(18.0, 26.0), r.range(18.0, 26.0), r.range(60.0, 185.0)),
                    District::Midtown => (r.range(16.0, 24.0), r.range(16.0, 24.0), r.range(36.0, 108.0)),
                    District::Construction => (r.range(17.0, 25.0), r.range(16.0, 24.0), r.range(34.0, 124.0)),
                    District::Industrial => (r.range(16.0, 24.0), r.range(16.0, 24.0), r.range(24.0, 68.0)),
                    District::Spire => continue,
                };
                let half = Vec2::new(hw, hd);
                // 64+ interconnected enterable multi-floor Glass Atriums & interior galleries!
                if atrium_count < 64 && roof <= 52.0 && half.min_element() >= 14.0 && r.chance(0.45) {
                    let ah = half.min(Vec2::splat(16.5));
                    self.glass_atrium_building((gx, gz), dist, pos, ah, 0.48, roof.min(34.0));
                    // Lush courtyard tree flanking the atrium entrance plaza.
                    let t_size = r.range(0.95, 1.40);
                    let t_pos = Vec3::new(pos.x + ah.x + 3.0, 0.20, pos.y + ah.y - 2.0);
                    self.solids.push(Solid::cylinder(t_pos + Vec3::Y * (1.35 * t_size), 0.095 * t_size, 1.35 * t_size, Surface::Wood, Role::Prop).tinted(0.35));
                    self.trees.push(Tree {
                        pos: t_pos,
                        size: t_size,
                    });
                    if atrium_count.is_multiple_of(2) {
                        self.glass_skybridge(
                            Vec3::new(pos.x + ah.x, 6.88, pos.y),
                            Vec3::new(pos.x + ah.x + 18.0, 6.88, pos.y),
                            2.1,
                        );
                    }
                    atrium_count += 1;
                    continue;
                }
                let glass_heavy = match dist {
                    District::Downtown => r.chance(0.68),
                    District::Midtown => r.chance(0.55),
                    District::Construction => r.chance(0.35),
                    _ => r.chance(0.32),
                };
                let crown = if matches!(dist, District::Downtown | District::Midtown | District::Construction) && r.chance(0.42) {
                    r.range(16.0, 48.0)
                } else {
                    0.0
                };
                self.sculpted_tower((gx, gz), dist, pos, half, roof, glass_heavy, crown, &mut r);

                // Attach climbable steel lattice Trusses & yellow pipes to exterior faces.
                if self.trusses.len() < 96 && r.chance(0.24) && roof <= 90.0 {
                    let pipe = r.chance(0.38);
                    let (base, normal) = match r.below(4) {
                        0 => (Vec3::new(pos.x, 0.2, pos.y + hd + 0.05), Vec3::Z),
                        1 => (Vec3::new(pos.x, 0.2, pos.y - hd - 0.05), Vec3::NEG_Z),
                        2 => (Vec3::new(pos.x + hw + 0.05, 0.2, pos.y), Vec3::X),
                        _ => (Vec3::new(pos.x - hw - 0.05, 0.2, pos.y), Vec3::NEG_X),
                    };
                    self.add_truss(base, (roof + 0.1).min(52.0), normal, if pipe { 0.48 } else { 0.56 }, pipe);
                }

                // Abundant rooftop sky-gardens & street trees (`120+` trees total!).
                if crown < 1.0 && r.chance(0.62) {
                    self.sky_garden(pos + Vec2::new(r.range(-3.0, 3.0), r.range(-3.0, 3.0)), Vec2::new(4.4, 3.0), roof, true);
                }
                if self.trees.len() < 260 && r.chance(0.36) {
                    let t_size = r.range(0.90, 1.38);
                    let t_pos = Vec3::new(pos.x - hw - 3.2, 0.20, pos.y + r.range(-6.0, 6.0));
                    self.solids.push(Solid::cylinder(t_pos + Vec3::Y * (1.35 * t_size), 0.095 * t_size, 1.35 * t_size, Surface::Wood, Role::Prop).tinted(0.35));
                    self.trees.push(Tree {
                        pos: t_pos,
                        size: t_size,
                    });
                }
                if crown < 1.0 && r.chance(0.25) {
                    self.vault_rail(Vec3::new(pos.x, roof, pos.y + hd * 0.45), Vec3::X, 2.8);
                }
                if r.chance(0.18) {
                    self.anchors.push(Vec3::new(pos.x + hw + 10.0, roof + 8.0, pos.y));
                }
                if r.chance(0.08) && self.stashes.len() < 40 {
                    let rarity = if roof > 90.0 { Rarity::Epic } else if roof > 48.0 { Rarity::Rare } else { Rarity::Common };
                    self.stashes.push(Stash { pos: Vec3::new(pos.x, roof, pos.y), rarity });
                }
                // Sweeping elevated skybridges & free-roam Swing Bars across avenues.
                if matches!(dist, District::Downtown | District::Midtown | District::Construction) && r.chance(0.24) {
                    let y = r.range(38.0, 68.0).min(roof - 2.0);
                    if y > 24.0 {
                        if r.chance(0.55) {
                            self.glass_skybridge(Vec3::new(pos.x + hw, y, pos.y), Vec3::new(pos.x + hw + 28.0, y, pos.y), 2.1);
                        } else {
                            self.add_swing_bar(Vec3::new(pos.x + hw + 10.0, y + 3.0, pos.y), Vec3::Z, 3.2);
                        }
                    }
                }
            }
        }
    }
    /// Boulevard asphalt strips built AFTER all buildings are registered so roads NEVER bleed under interiors.
    fn build_boulevards(&mut self) {
        let deck = REBORN_HALF_EXTENT + 20.0;
        let footprints: Vec<(Vec2, Vec2)> = self.buildings.iter().map(|b| (b.min, b.max)).collect();
        let clips = |x0: f32, z0: f32, x1: f32, z1: f32| -> bool {
            footprints.iter().any(|(lo, hi)| x1 > lo.x - 0.8 && x0 < hi.x + 0.8 && z1 > lo.y - 0.8 && z0 < hi.y + 0.8)
        };
        let step = 12.0f32;
        for k in -4..=4 {
            let coord = k as f32 * 220.0;
            let mut s = -deck;
            while s < deck {
                let s1 = (s + step).min(deck);
                if !clips(s, coord - 14.0, s1, coord + 14.0) {
                    self.box_tinted(Vec3::new(s, 0.19, coord - 14.0), Vec3::new(s1, 0.215, coord + 14.0), Surface::Asphalt, Role::Decor, 0.38);
                    self.box_tinted(Vec3::new(s, 0.215, coord - 0.45), Vec3::new(s1, 0.23, coord + 0.45), Surface::White, Role::Decor, 0.96);
                }
                if !clips(coord - 14.0, s, coord + 14.0, s1) {
                    self.box_tinted(Vec3::new(coord - 14.0, 0.19, s), Vec3::new(coord + 14.0, 0.215, s1), Surface::Asphalt, Role::Decor, 0.38);
                    self.box_tinted(Vec3::new(coord - 0.45, 0.215, s), Vec3::new(coord + 0.45, 0.23, s1), Surface::White, Role::Decor, 0.96);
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
        .with_trusses(g.trusses);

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
