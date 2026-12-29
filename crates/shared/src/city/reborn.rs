//! Futuristic Mirror's Edge Catalyst / PARKOUR Reborn-inspired "Glass City" map.
//!
//! 100% clean-room procedural architecture (~1.8 km coastal megacity):
//! - Stark-white monolithic concrete & brushed titanium skyscrapers, cerulean/teal
//!   reflective curtain-wall glass facades, cantilevered stepped sky-terraces,
//! - Vivid crimson/vermilion Runner's Vision flow cues (jump boards, vault rails,
//!   wallrun billboards, horizontal Swing Bars), yellow climb pipes, cyan ziplines
//!   and futuristic spring pads,
//! - Lush rooftop sky-gardens with minimalist trees and white marble planters,
//! - Elevated futuristic monorail viaducts with sleek gliding mag-trams,
//! - Open-plan sunlit white marble glass lobbies, atriums, skybridges, openable
//!   sliding glass doors, and smashable glass exit panes,
//! - 5 distinct futuristic districts, 6 dedicated bot-verified Reborn Time Trials,
//!   and sunlit azure coastal ocean horizon.

use super::{
    BLOCKS, Building, City, Course, District, Fan, HALF_EXTENT, Interior, Kit, Lamp, Level, Link,
    LinkKind, MagTram, Rarity, Rooms, Spawn, Stash, Tree, block_center,
};
use crate::GameMode;
use crate::bot::{Leg, Waypoint};
use crate::missions::{Kind as MissionKind, Mission, Rules as MissionRules, Task};
use crate::movement::yaw_of;
use crate::rng::Rng;
use crate::world::{
    Billboard, Door, DoorKind, Features, LandingMat, Pad, Part, Role, Solid, Surface, SwingBar,
    Zipline,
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

    fn register_building(&mut self, block: (i32, i32), district: District, min: Vec2, max: Vec2, roof: f32) -> usize {
        let idx = self.buildings.len();
        self.buildings.push(Building { block, district, min, max, roof, tower: None });
        idx
    }

    /// Sleek stark-white + cerulean glass futuristic tower with crisp cantilevered trim.
    #[allow(clippy::too_many_arguments)]
    fn glass_tower(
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
        // Stark-white monolithic plinth (street to 6.5 m) + glowing cyan accent band.
        let plinth = (roof * 0.25).clamp(5.0, 9.0);
        self.box_tinted(
            Vec3::new(lo.x, 0.0, lo.y),
            Vec3::new(hi.x, plinth, hi.y),
            Surface::White,
            Role::Building,
            0.95,
        );
        // Main architectural shaft: gleaming cerulean curtain glass OR stark-white concrete with glass ribs.
        let shaft_surf = if glass_heavy { Surface::FacadeGlass } else { Surface::White };
        let shaft_tint = if glass_heavy { 0.15 + r.f() * 0.25 } else { 0.92 };
        self.box_tinted(
            Vec3::new(lo.x, plinth - 0.1, lo.y),
            Vec3::new(hi.x, roof - 0.55, hi.y),
            shaft_surf,
            Role::Building,
            shaft_tint,
        );
        // Clean stark-white concrete roof slab with brushed titanium coping rim.
        self.box_tinted(
            Vec3::new(lo.x - 0.18, roof - 0.55, lo.y - 0.18),
            Vec3::new(hi.x + 0.18, roof, hi.y + 0.18),
            Surface::White,
            Role::Building,
            0.98,
        );
        // Subtle architectural cyan/glass horizontal reveal band near roofline.
        self.box_tinted(
            Vec3::new(lo.x - 0.22, roof - 0.72, lo.y - 0.22),
            Vec3::new(hi.x + 0.22, roof - 0.54, hi.y + 0.22),
            if r.chance(0.45) { Surface::NeonCyan } else { Surface::Metal },
            Role::Decor,
            0.85,
        );

        // Optional recessed curtain-wall glass vertical fins on white towers for Mirror's Edge depth.
        if !glass_heavy && half.x > 10.0 && half.y > 10.0 {
            let inset = 0.08;
            self.box_tinted(
                Vec3::new(lo.x + 2.4, plinth + 0.5, lo.y - inset),
                Vec3::new(hi.x - 2.4, roof - 1.4, hi.y + inset),
                Surface::FacadeGlass,
                Role::Decor,
                0.22,
            );
            self.box_tinted(
                Vec3::new(lo.x - inset, plinth + 0.5, lo.y + 2.4),
                Vec3::new(hi.x + inset, roof - 1.4, hi.y - 2.4),
                Surface::FacadeGlass,
                Role::Decor,
                0.22,
            );
        }

        // Optional towering architectural crown / setback spire for skyline drama.
        if crown_h > 6.0 && half.min_element() > 11.0 {
            let ch = half * 0.58;
            let top = roof + crown_h;
            self.box_tinted(
                Vec3::new(center.x - ch.x, roof - 0.2, center.y - ch.y),
                Vec3::new(center.x + ch.x, top - 0.5, center.y + ch.y),
                Surface::FacadeGlass,
                Role::Building,
                0.18,
            );
            self.box_tinted(
                Vec3::new(center.x - ch.x - 0.2, top - 0.5, center.y - ch.y - 0.2),
                Vec3::new(center.x + ch.x + 0.2, top, center.y + ch.y + 0.2),
                Surface::White,
                Role::Building,
                0.98,
            );
            // Slanted futuristic white fin rising along one edge of the crown.
            self.box_tinted(
                Vec3::new(center.x + ch.x - 0.5, roof, center.y - ch.y + 1.0),
                Vec3::new(center.x + ch.x + 0.35, top + 6.5, center.y + ch.y - 1.0),
                Surface::White,
                Role::Decor,
                0.98,
            );
            self.box_tinted(
                Vec3::new(center.x + ch.x + 0.30, roof + 2.0, center.y - ch.y + 1.4),
                Vec3::new(center.x + ch.x + 0.42, top + 5.8, center.y + ch.y - 1.4),
                Surface::NeonCyan,
                Role::Decor,
                0.8,
            );
        }

        self.register_building(block, district, lo, hi, roof)
    }

    /// Minimalist sunlit sky-garden planter on a white roof terrace.
    fn sky_garden(&mut self, center: Vec2, half: Vec2, y: f32, with_tree: bool) {
        let lo = center - half;
        let hi = center + half;
        // White marble planter box.
        self.box_tinted(
            Vec3::new(lo.x, y, lo.y),
            Vec3::new(hi.x, y + 0.52, hi.y),
            Surface::Marble,
            Role::Prop,
            0.08,
        );
        // Vivid rooftop lawn inset.
        self.box_mm(
            Vec3::new(lo.x + 0.35, y + 0.48, lo.y + 0.35),
            Vec3::new(hi.x - 0.35, y + 0.58, hi.y - 0.35),
            Surface::Grass,
            Role::Decor,
        );
        // Clear low architectural glass wind-edge along one side.
        self.box_mm(
            Vec3::new(lo.x, y + 0.52, hi.y - 0.08),
            Vec3::new(hi.x, y + 1.15, hi.y),
            Surface::Pane,
            Role::Decor,
        );
        if with_tree {
            self.solids.push(
                Solid::cylinder(Vec3::new(center.x, y + 1.85, center.y), 0.11, 1.35, Surface::Wood, Role::Prop).tinted(0.35),
            );
            self.trees.push(Tree { pos: Vec3::new(center.x, y + 0.56, center.y), size: 0.92 });
        }
    }

    /// Vivid crimson Runner's Vision rooftop jump board / springboard ramp.
    fn runner_jump_board(&mut self, at: Vec3, dir: Vec3) {
        let fwd = Vec3::new(dir.x, 0.0, dir.z).normalize_or(Vec3::NEG_Z);
        let right = Vec3::new(-fwd.z, 0.0, fwd.x);
        // Crisp crimson edge accent strip + low sloped kick board.
        let rot = Quat::from_rotation_y(yaw_of(fwd));
        self.solids.push(
            Solid::block(at + Vec3::Y * 0.03, Vec3::new(1.8, 0.03, 0.85), Surface::RunnerRed, Role::Decor).rotated(rot),
        );
        // Side chevron brackets.
        for s in [-1.65f32, 1.65] {
            self.solids.push(
                Solid::block(at + right * s + Vec3::Y * 0.24, Vec3::new(0.10, 0.24, 0.70), Surface::RunnerRed, Role::Decor).rotated(rot),
            );
        }
    }

    /// Crimson vault rail obstacle (height 0.95 m — ideal for Reborn Speed Vault & Slide Vault!).
    fn vault_rail(&mut self, at: Vec3, along: Vec3, half_len: f32) {
        let dir = Vec3::new(along.x, 0.0, along.z).normalize_or(Vec3::X);
        let rot = Quat::from_rotation_y(f32::atan2(-dir.z, dir.x));
        self.solids.push(
            Solid::block(at + Vec3::Y * 0.46, Vec3::new(half_len, 0.46, 0.22), Surface::White, Role::Prop).rotated(rot),
        );
        self.solids.push(
            Solid::block(at + Vec3::Y * 0.95, Vec3::new(half_len + 0.02, 0.06, 0.26), Surface::RunnerRed, Role::Route).rotated(rot),
        );
    }

    /// Low glass slide barrier (clear space y..y+1.15 m to slide under, glass beam y+1.18..y+2.5 m).
    fn slide_gate(&mut self, at: Vec3, across: Vec3, half_w: f32) {
        let dir = Vec3::new(across.x, 0.0, across.z).normalize_or(Vec3::X);
        let rot = Quat::from_rotation_y(f32::atan2(-dir.z, dir.x));
        // Side white/titanium stanchions.
        for s in [-half_w, half_w] {
            self.solids.push(
                Solid::block(at + dir * s + Vec3::Y * 1.4, Vec3::new(0.16, 1.4, 0.24), Surface::White, Role::Prop).rotated(rot),
            );
        }
        // Overhead glass panel + vivid crimson bottom warning bar (1.18 m clearance for sliding!).
        self.solids.push(
            Solid::block(at + Vec3::Y * 1.95, Vec3::new(half_w, 0.72, 0.14), Surface::Pane, Role::Prop).rotated(rot),
        );
        self.solids.push(
            Solid::block(at + Vec3::Y * 1.24, Vec3::new(half_w, 0.07, 0.20), Surface::RunnerRed, Role::Decor).rotated(rot),
        );
    }

    /// Translucent architectural glass skybridge connecting two platforms smoothly.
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
        // White marble walkway slab + brushed titanium spine.
        self.solids.push(
            Solid::block(mid - Vec3::Y * 0.16, Vec3::new(len * 0.5 + 0.4, 0.16, half_w), Surface::Marble, Role::Route).rotated(rot).tinted(0.06),
        );
        self.solids.push(
            Solid::block(mid - Vec3::Y * 0.42, Vec3::new(len * 0.5, 0.10, half_w * 0.72), Surface::Metal, Role::Decor).rotated(rot),
        );
        // Glowing cyan architectural edge strips + clear glass balustrades on both sides.
        for s in [-1.0f32, 1.0] {
            self.solids.push(
                Solid::block(mid + side * s * (half_w + 0.04) + Vec3::Y * 0.62, Vec3::new(len * 0.5, 0.62, 0.04), Surface::Pane, Role::Prop).rotated(rot),
            );
            self.solids.push(
                Solid::block(mid + side * s * (half_w + 0.05) + Vec3::Y * 1.26, Vec3::new(len * 0.5, 0.04, 0.07), Surface::White, Role::Decor).rotated(rot),
            );
            self.solids.push(
                Solid::block(mid + side * s * (half_w + 0.06) - Vec3::Y * 0.14, Vec3::new(len * 0.5, 0.05, 0.05), Surface::NeonCyan, Role::Decor).rotated(rot),
            );
        }
    }

    /// Horizontal crimson Swing Bar suspended across a gap with brushed titanium mounting arms.
    fn add_swing_bar(&mut self, pos: Vec3, axis: Vec3, half_len: f32) {
        let axis = Vec3::new(axis.x, 0.0, axis.z).normalize_or(Vec3::X);
        self.bars.push(SwingBar { pos, axis, half_len });
        let rot = Quat::from_rotation_arc(Vec3::Y, axis);
        // Vivid crimson horizontal grip pole (visual Decor — physics handled by SwingBar feature!).
        self.solids.push(
            Solid::cylinder(pos, 0.065, half_len, Surface::RunnerRed, Role::Decor).rotated(rot),
        );
        // End mount collars + subtle vertical suspension struts.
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
        // Solid white runnable backing panel (collidable for wallrunning!).
        self.solids.push(
            Solid::block(pos - n * 0.18, Vec3::new(half_w, half_h, 0.18), Surface::White, Role::Route).rotated(rot),
        );
        // Vivid crimson/vermilion Runner's Vision running stripe & glowing cyan edge trim.
        self.solids.push(
            Solid::block(pos + n * 0.02, Vec3::new(half_w - 0.2, 0.36, 0.03), Surface::RunnerOrange, Role::Decor).rotated(rot),
        );
        self.solids.push(
            Solid::block(pos + n * 0.02 + Vec3::Y * (half_h - 0.22), Vec3::new(half_w, 0.10, 0.05), Surface::RunnerRed, Role::Decor).rotated(rot),
        );
        self.solids.push(
            Solid::block(pos + n * 0.02 - Vec3::Y * (half_h - 0.22), Vec3::new(half_w, 0.10, 0.05), Surface::NeonCyan, Role::Decor).rotated(rot),
        );
    }

    /// Electric cyan futuristic launch pad + soft landing mat.
    fn add_launch_pad(&mut self, from: Vec3, to: Vec3, clearance: f32) {
        let launch = super::pieces::launch(from + Vec3::Y * 0.15, to, clearance);
        self.pads.push(Pad { pos: from, radius: 1.35, launch });
        self.solids.push(Solid::cylinder(from + Vec3::Y * 0.06, 1.45, 0.06, Surface::Metal, Role::Decor));
        self.solids.push(Solid::cylinder(from + Vec3::Y * 0.13, 1.15, 0.03, Surface::NeonCyan, Role::Decor));
        self.mats.push(LandingMat { pos: to, half: Vec2::splat(2.4) });
        self.solids.push(Solid::block(to + Vec3::Y * 0.06, Vec3::new(2.2, 0.06, 2.2), Surface::RunnerRed, Role::Decor));
    }

    /// Electric cyan Mag-Rope zipline with sleek white anchor pylons.
    fn add_zipline(&mut self, a: Vec3, b: Vec3) {
        self.zips.push(Zipline { a, b });
        let d = b - a;
        let rot = Quat::from_rotation_arc(Vec3::Y, d.normalize_or(Vec3::Y));
        self.solids.push(Solid::cylinder((a + b) * 0.5, 0.035, d.length() * 0.5, Surface::NeonCyan, Role::Decor).rotated(rot));
        for p in [a, b] {
            self.solids.push(Solid::cylinder(p - Vec3::Y * 1.5, 0.10, 1.5, Surface::White, Role::Decor));
            self.solids.push(Solid::block(p + Vec3::Y * 0.12, Vec3::splat(0.22), Surface::NeonCyan, Role::Decor));
        }
    }

    /// Futuristic open-plan Corporate Glass Lobby & Sunlit White Marble Atrium Building!
    /// Built directly into traversal routes: clear glass exterior, sunlit marble atrium,
    /// floating marble stairs, glowing ceiling light strips, openable sliding glass doors,
    /// and smashable upper glass exit panes!
    fn glass_atrium_building(&mut self, block: (i32, i32), district: District, center: Vec2, half: Vec2, base_y: f32, roof: f32) -> usize {
        let lo = center - half;
        let hi = center + half;
        let k = self.interiors.len() as u16;
        let b_idx = self.register_building(block, district, lo, hi, roof);
        let hull = self.solids.len();
        // Hidden hull solid for exterior bounds / Part::Hull bookkeeping (not colliding — shell collides!).
        self.solids.push(Solid {
            part: Part::Hull(k),
            ..Solid::from_min_max(Vec3::new(lo.x, base_y, lo.y), Vec3::new(hi.x, roof, hi.y), Surface::FacadeGlass, Role::Hidden)
        });

        let wall_t = 0.35;
        let mid_y = base_y + 6.4;
        let mut lamps = Vec::new();
        let mut entries = Vec::new();
        let mut panes = Vec::new();

        // Ground marble lobby floor.
        self.solids.push(Solid {
            part: Part::Shell(k),
            ..Solid::from_min_max(Vec3::new(lo.x, base_y - 0.4, lo.y), Vec3::new(hi.x, base_y, hi.y), Surface::Marble, Role::Building).tinted(0.05)
        });
        // Upper mezzanine marble floor (open atrium void on the -X/+Z half for soaring sunlight!).
        if roof - base_y > 11.0 {
            self.solids.push(Solid {
                part: Part::Shell(k),
                ..Solid::from_min_max(
                    Vec3::new(lo.x + wall_t, mid_y - 0.32, lo.y + wall_t),
                    Vec3::new(hi.x - wall_t, mid_y, center.y - 1.5),
                    Surface::Marble,
                    Role::Building,
                ).tinted(0.05)
            });
            // Glass balustrade overlooking the double-height marble atrium.
            self.solids.push(Solid {
                part: Part::Inside(k),
                ..Solid::from_min_max(
                    Vec3::new(lo.x + 1.0, mid_y, center.y - 1.56),
                    Vec3::new(hi.x - 1.0, mid_y + 1.05, center.y - 1.48),
                    Surface::Pane,
                    Role::Prop,
                )
            });
        }
        // Roof deck slab with dramatic central glass skylight pouring daylight into the atrium!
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
        // Walkable translucent skylight dome/pane over the atrium center!
        self.solids.push(Solid {
            part: Part::Shell(k),
            ..Solid::from_min_max(
                Vec3::new(center.x - sky_half.x, roof - 0.16, center.y - sky_half.y),
                Vec3::new(center.x + sky_half.x, roof, center.y + sky_half.y),
                Surface::Pane,
                Role::Building,
            )
        });

        // Four sleek structural corner white pillars + floor-to-ceiling clear glass walls with wide doorway openings!
        let p_w = 1.6;
        for sx in [-1.0f32, 1.0] {
            for sz in [-1.0f32, 1.0] {
                let cx = if sx < 0.0 { lo.x + p_w * 0.5 } else { hi.x - p_w * 0.5 };
                let cz = if sz < 0.0 { lo.y + p_w * 0.5 } else { hi.y - p_w * 0.5 };
                self.solids.push(Solid {
                    part: Part::Shell(k),
                    ..Solid::from_min_max(
                        Vec3::new(cx - p_w * 0.5, base_y, cz - p_w * 0.5),
                        Vec3::new(cx + p_w * 0.5, roof, cz + p_w * 0.5),
                        Surface::White,
                        Role::Building,
                    ).tinted(0.98)
                });
            }
        }

        // Front (+Z) and Back (-Z) clear glass curtain walls with wide centered sliding glass entrances!
        let door_hw = 1.45;
        let door_h = 2.85;
        for (side_z, normal_z) in [(hi.y - wall_t * 0.5, 1.0f32), (lo.y + wall_t * 0.5, -1.0f32)] {
            // Left and right glass wings beside the sliding door.
            self.solids.push(Solid {
                part: Part::Shell(k),
                ..Solid::from_min_max(Vec3::new(lo.x + p_w, base_y, side_z - 0.06), Vec3::new(center.x - door_hw, roof - 0.45, side_z + 0.06), Surface::Pane, Role::Building)
            });
            self.solids.push(Solid {
                part: Part::Shell(k),
                ..Solid::from_min_max(Vec3::new(center.x + door_hw, base_y, side_z - 0.06), Vec3::new(hi.x - p_w, roof - 0.45, side_z + 0.06), Surface::Pane, Role::Building)
            });
            // Glass transom above the sliding entrance door.
            self.solids.push(Solid {
                part: Part::Shell(k),
                ..Solid::from_min_max(Vec3::new(center.x - door_hw, base_y + door_h, side_z - 0.06), Vec3::new(center.x + door_hw, roof - 0.45, side_z + 0.06), Surface::Pane, Role::Building)
            });
            // Sleek white cantilevered entrance canopy + glowing cyan fascia light!
            let out_z0 = side_z + normal_z * 0.06;
            let out_z1 = side_z + normal_z * 2.4;
            let (za, zb) = (out_z0.min(out_z1), out_z0.max(out_z1));
            self.solids.push(Solid {
                part: Part::Shell(k),
                ..Solid::from_min_max(Vec3::new(center.x - door_hw - 1.2, base_y + door_h + 0.08, za), Vec3::new(center.x + door_hw + 1.2, base_y + door_h + 0.30, zb), Surface::White, Role::Decor)
            });
            self.solids.push(Solid {
                part: Part::Shell(k),
                ..Solid::from_min_max(Vec3::new(center.x - door_hw - 1.2, base_y + door_h + 0.14, out_z1 - 0.05), Vec3::new(center.x + door_hw + 1.2, base_y + door_h + 0.24, out_z1 + 0.05), Surface::NeonCyan, Role::Decor)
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

        // East (+X) and West (-X) glass walls with smashable glass exit pane on mezzanine!
        for (side_x, normal_x) in [(hi.x - wall_t * 0.5, 1.0f32), (lo.x + wall_t * 0.5, -1.0f32)] {
            if roof - base_y > 11.0 && normal_x > 0.0 {
                // Smashable glass exit pane at mid_y facing +X!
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

        // Smooth wide futuristic floating white marble ramp/stairs from lobby floor to mezzanine (and crimson accent rail).
        if roof - base_y > 11.0 {
            let p0 = Vec3::new(center.x - 4.5, base_y, center.y + 3.5);
            let p1 = Vec3::new(center.x - 4.5, mid_y, center.y - 3.5);
            let d = p1 - p0;
            let len = d.length();
            let rot = Quat::from_rotation_x(-d.y.atan2((p1.z - p0.z).abs()));
            self.solids.push(Solid {
                part: Part::Inside(k),
                ..Solid::block((p0 + p1) * 0.5 - Vec3::Y * 0.16, Vec3::new(1.5, 0.16, len * 0.5 + 0.2), Surface::Marble, Role::Route).rotated(rot).tinted(0.04)
            });
            // Crimson Runner's Vision flow stripe along the atrium floor!
            self.solids.push(Solid {
                part: Part::Inside(k),
                ..Solid::from_min_max(Vec3::new(center.x - 0.45, base_y + 0.005, lo.y + 1.0), Vec3::new(center.x + 0.45, base_y + 0.025, hi.y - 1.0), Surface::RunnerRed, Role::Decor)
            });
        }

        // Warm-white architectural ceiling light strips + indoor planters!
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
        // Indoor minimalist marble reception sculpture & greenery.
        self.solids.push(Solid {
            part: Part::Inside(k),
            ..Solid::from_min_max(Vec3::new(center.x + 3.8, base_y, center.y - 1.6), Vec3::new(center.x + 5.2, base_y + 1.02, center.y + 1.6), Surface::White, Role::Prop)
        });
        self.solids.push(Solid {
            part: Part::Inside(k),
            ..Solid::from_min_max(Vec3::new(center.x + 3.7, base_y + 0.98, center.y - 1.5), Vec3::new(center.x + 3.82, base_y + 1.05, center.y + 1.5), Surface::NeonCyan, Role::Decor)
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

    /// Elevated futuristic monorail viaduct with stark-white tapered piers, glowing cyan rails,
    /// and sleek gliding mag-trams!
    fn build_monorail(&mut self) {
        // Two perpendicular elevated monorail lines crisscrossing Glass City right in sight of
        // Zephyr Terrace, Anchor Glass Core, Prism Plaza, and Skyline Transit Hub!
        let lines: [(Vec3, Vec3, f32); 4] = [
            // East-West sky-line across Zephyr Terrace -> Prism Plaza (clearly visible from spawn!)
            (Vec3::new(-760.0, 34.0, 215.0), Vec3::new(760.0, 34.0, 215.0), 34.0),
            // East-West northern express
            (Vec3::new(-760.0, 44.0, -250.0), Vec3::new(760.0, 44.0, -250.0), 38.0),
            // North-South Transit Hub viaduct
            (Vec3::new(-250.0, 38.0, -760.0), Vec3::new(-250.0, 38.0, 760.0), 36.0),
            // North-South Anchor Glass Core viaduct
            (Vec3::new(250.0, 48.0, -760.0), Vec3::new(250.0, 48.0, 760.0), 40.0),
        ];
        for (idx, (a, b, speed)) in lines.into_iter().enumerate() {
            let d = b - a;
            let len = d.length();
            let dir = d / len;
            let along_x = dir.x.abs() > 0.5;
            let mid = (a + b) * 0.5;
            let half = if along_x { Vec3::new(len * 0.5, 0.55, 2.3) } else { Vec3::new(2.3, 0.55, len * 0.5) };
            // Stark-white elevated concrete guideway beam.
            self.solids.push(Solid::block(mid - Vec3::Y * 0.55, half, Surface::White, Role::Route).tinted(0.96));
            // Twin glowing electric-cyan levitation rails along top edges.
            let side = if along_x { Vec3::Z } else { Vec3::X };
            let rail_h = if along_x { Vec3::new(len * 0.5, 0.08, 0.14) } else { Vec3::new(0.14, 0.08, len * 0.5) };
            for s in [-1.85f32, 1.85] {
                self.solids.push(Solid::block(mid + side * s + Vec3::Y * 0.05, rail_h, Surface::NeonCyan, Role::Decor));
            }
            // Sleek tapered white concrete piers every 100 m along avenues.
            let piers = (len / 100.0) as i32;
            for k in 0..=piers {
                let p = a.lerp(b, k as f32 / piers as f32);
                self.box_tinted(
                    Vec3::new(p.x - 1.1, 0.0, p.z - 1.1),
                    Vec3::new(p.x + 1.1, p.y - 1.0, p.z + 1.1),
                    Surface::White,
                    Role::Building,
                    0.96,
                );
            }
            // Spawn 3 sleek gliding mag-trams per monorail line!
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

    /// Build the iconic gleaming 235 m stark-white & cerulean glass Apex Monolith at `(0, 0)`.
    fn build_apex_monolith(&mut self) -> Vec<usize> {
        let mut tiers = Vec::new();
        // Sunlit white-marble reflecting plaza at the Monolith's base.
        self.box_tinted(Vec3::new(-92.0, -0.4, -92.0), Vec3::new(92.0, 0.35, 92.0), Surface::Marble, Role::Ground, 0.04);
        // Reflecting water pools framing the Monolith base.
        for sx in [-1.0f32, 1.0] {
            self.box_mm(Vec3::new(sx * 56.0 - 16.0, 0.20, -48.0), Vec3::new(sx * 56.0 + 16.0, 0.36, 48.0), Surface::Water, Role::Decor);
        }
        // Stepped futuristic white-and-glass megatower setbacks: each climbable & reachable!
        let specs: [(f32, f32, bool); 6] = [
            (40.0, 26.0, false),
            (32.0, 56.0, true),
            (25.0, 90.0, false),
            (19.0, 130.0, true),
            (13.5, 178.0, false),
            (8.5, 228.0, true),
        ];
        let mut prev_y = 0.0f32;
        for (i, (h, top, glass)) in specs.into_iter().enumerate() {
            let surf = if glass { Surface::FacadeGlass } else { Surface::White };
            self.box_tinted(Vec3::new(-h, prev_y - 0.2, -h), Vec3::new(h, top - 0.5, h), surf, Role::Building, if glass { 0.16 } else { 0.98 });
            self.box_tinted(Vec3::new(-h - 0.25, top - 0.5, -h - 0.25), Vec3::new(h + 0.25, top, h + 0.25), Surface::White, Role::Building, 0.98);
            // Glowing cyan vertical architectural fins along the four corners!
            for sx in [-1.0f32, 1.0] {
                for sz in [-1.0f32, 1.0] {
                    self.box_mm(
                        Vec3::new(sx * h - 0.22, prev_y, sz * h - 0.22),
                        Vec3::new(sx * h + 0.22, top, sz * h + 0.22),
                        if i % 2 == 0 { Surface::NeonCyan } else { Surface::RunnerRed },
                        Role::Decor,
                    );
                }
            }
            let b = self.register_building((8, 8), District::Spire, Vec2::splat(-h), Vec2::splat(h), top);
            tiers.push(b);
            prev_y = top;
        }
        // Iconic summit sky-garden & crimson beacon needle at 235 m!
        self.sky_garden(Vec2::ZERO, Vec2::splat(3.6), 228.0, true);
        self.solids.push(Solid::cylinder(Vec3::new(0.0, 246.0, 0.0), 0.35, 18.0, Surface::White, Role::Decor));
        self.solids.push(Solid::cylinder(Vec3::new(0.0, 265.0, 0.0), 0.18, 2.0, Surface::NeonCyan, Role::Decor));
        tiers
    }

    /// Build the 6 signature hero parkour routes & Time Trials with 100% bot-verified geometry!
    fn build_hero_routes(&mut self, apex_tiers: &[usize]) {
        // --- 1. ZEPHYR FLOW (Novice — Zephyr Terrace spawn showcase!) ---
        // Right at spawn: sunlit white stepped terraces, sky-gardens, crimson jump boards,
        // vault rails, glass skybridge, looking straight across at the gleaming Glass Atrium,
        // elevated mag-tram monorail, and soaring Apex Monolith!
        let z0 = self.glass_tower((8, 12), District::Starter, Vec2::new(-32.0, 340.0), Vec2::new(14.0, 14.0), 22.0, false, 0.0, &mut self.rng(1, 1, 701));
        let z1 = self.glass_tower((9, 12), District::Starter, Vec2::new(4.0, 340.0), Vec2::new(14.0, 14.0), 22.0, true, 0.0, &mut self.rng(1, 2, 701));
        let z2 = self.glass_tower((9, 12), District::Starter, Vec2::new(40.0, 340.0), Vec2::new(14.0, 14.0), 23.0, false, 0.0, &mut self.rng(1, 3, 701));
        let z3 = self.glass_tower((9, 11), District::Starter, Vec2::new(40.0, 304.0), Vec2::new(14.0, 14.0), 23.0, true, 0.0, &mut self.rng(1, 4, 701));
        let z4 = self.glass_tower((8, 11), District::Starter, Vec2::new(4.0, 304.0), Vec2::new(14.0, 14.0), 24.0, false, 0.0, &mut self.rng(1, 5, 701));
        // Rooftop sky-gardens, crimson jump boards, and vault rails along Zephyr Terrace!
        self.sky_garden(Vec2::new(-32.0, 349.0), Vec2::new(5.5, 3.0), 22.0, true);
        self.sky_garden(Vec2::new(4.0, 349.0), Vec2::new(5.0, 3.0), 22.0, true);
        self.sky_garden(Vec2::new(40.0, 349.0), Vec2::new(5.0, 3.0), 23.0, true);
        self.sky_garden(Vec2::new(4.0, 295.0), Vec2::new(5.5, 3.0), 24.0, true);
        self.runner_jump_board(Vec3::new(-18.6, 22.0, 340.0), Vec3::X);
        self.vault_rail(Vec3::new(4.0, 22.0, 340.0), Vec3::Z, 3.5);
        self.runner_jump_board(Vec3::new(17.4, 22.0, 340.0), Vec3::X);
        self.glass_skybridge(Vec3::new(40.0, 23.0, 326.0), Vec3::new(40.0, 23.0, 318.0), 2.4);
        self.runner_jump_board(Vec3::new(26.6, 23.0, 304.0), Vec3::NEG_X);
        // Showcase horizontal Swing Bar right off the south terrace of z4 for free-roam fun!
        self.add_swing_bar(Vec3::new(-14.0, 26.5, 304.0), Vec3::Z, 2.8);
        // Showcase Wallrun Billboard flanking z0->z1 vista!
        self.add_wallrun_billboard(Vec3::new(-14.0, 25.0, 325.0), Vec3::Z, 6.0, 2.6);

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
        self.add_course("Zephyr Flow", "Sunlit stark-white terraces, sky-gardens, crimson jump boards and glass skybridge", Level::Novice, Kit::None, District::Starter, zephyr_gates, zephyr_path);

        // --- 2. ATRIUM RUSH (Novice — Seamless Indoor-Outdoor Sunlit Glass Atrium right beside spawn!) ---
        // Flagship Glass Atrium sitting directly north of Zephyr Terrace spawn (`(-32, 300)`)!
        let a_in = self.glass_atrium_building((8, 11), District::Starter, Vec2::new(-32.0, 286.0), Vec2::new(14.0, 14.0), 0.2, 22.0);
        let a_out = self.glass_tower((8, 10), District::Starter, Vec2::new(-32.0, 248.0), Vec2::new(14.0, 14.0), 18.0, true, 0.0, &mut self.rng(2, 1, 702));
        // Second flagship Glass Atrium at street level beside z0 (`(-32, 376)`)!
        let _a_south = self.glass_atrium_building((8, 12), District::Starter, Vec2::new(-32.0, 378.0), Vec2::new(14.0, 13.0), 0.2, 22.0);
        // White plaza ramp connecting atrium roof/entry smoothly!
        self.glass_skybridge(Vec3::new(-32.0, 22.0, 326.0), Vec3::new(-32.0, 22.0, 300.0), 2.8);
        self.runner_jump_board(Vec3::new(-32.0, 22.0, 272.6), Vec3::NEG_Z);
        let atrium_path = vec![
            Waypoint::new(Vec3::new(-32.0, 0.2, 305.0), Leg::Run),
            Waypoint::new(Vec3::new(-32.0, 0.2, 286.0), Leg::Run),
            Waypoint::new(Vec3::new(-32.0, 0.2, 266.0), Leg::Run),
            Waypoint::new(Vec3::new(-32.0, 0.2, 263.0), Leg::Pad),
            Waypoint::new(Vec3::new(-32.0, 18.0, 254.0), Leg::Land),
            Waypoint::new(Vec3::new(-32.0, 18.0, 244.0), Leg::Run),
        ];
        self.add_launch_pad(Vec3::new(-32.0, 0.2, 263.0), Vec3::new(-32.0, 18.0, 254.0), 4.5);
        let atrium_gates = vec![
            Vec3::new(-32.0, 0.2, 302.0),
            Vec3::new(-32.0, 0.2, 286.0),
            Vec3::new(-32.0, 0.2, 266.0),
            Vec3::new(-32.0, 18.0, 244.0),
        ];
        self.add_link(LinkKind::Pad, a_in, a_out, atrium_path[2..=4].to_vec());
        self.add_course("Atrium Rush", "Flow straight through sunlit glass lobby doors, white marble atrium and spring pad", Level::Novice, Kit::None, District::Starter, atrium_gates, atrium_path);

        // --- 3. SWING CANYON (Intermediate — Anchor Glass Core horizontal Swing Bars!) ---
        let s0 = self.glass_tower((11, 9), District::Downtown, Vec2::new(280.0, 40.0), Vec2::new(15.0, 14.0), 48.0, true, 0.0, &mut self.rng(3, 1, 703));
        let s1 = self.glass_tower((11, 8), District::Downtown, Vec2::new(280.0, -4.0), Vec2::new(15.0, 14.0), 48.0, false, 0.0, &mut self.rng(3, 2, 703));
        let s2 = self.glass_tower((11, 8), District::Downtown, Vec2::new(280.0, -48.0), Vec2::new(15.0, 14.0), 48.0, true, 0.0, &mut self.rng(3, 3, 703));
        let s3 = self.glass_tower((11, 7), District::Downtown, Vec2::new(280.0, -92.0), Vec2::new(15.0, 14.0), 48.0, false, 0.0, &mut self.rng(3, 4, 703));
        // Three iconic crimson horizontal Swing Bars spanning the 16 m glass canyons!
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

        // --- 4. PRISM BILLBOARDS (Intermediate — Prism Plaza Wallrun Billboards & Slides!) ---
        let p0 = self.glass_tower((14, 9), District::Midtown, Vec2::new(560.0, 60.0), Vec2::new(14.0, 14.0), 36.0, false, 0.0, &mut self.rng(4, 1, 704));
        let p1 = self.glass_tower((14, 9), District::Midtown, Vec2::new(560.0, 20.0), Vec2::new(14.0, 14.0), 36.0, true, 0.0, &mut self.rng(4, 2, 704));
        let p2 = self.glass_tower((14, 8), District::Midtown, Vec2::new(560.0, -20.0), Vec2::new(14.0, 14.0), 36.0, false, 0.0, &mut self.rng(4, 3, 704));
        let p3 = self.glass_tower((14, 8), District::Midtown, Vec2::new(560.0, -60.0), Vec2::new(14.0, 14.0), 36.0, true, 0.0, &mut self.rng(4, 4, 704));
        // Long vivid orange/red Wallrun Billboards right along the 12 m gaps!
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
        self.add_course("Prism Billboards", "Wallrun chained Runner's Vision facade billboards and slide under glass atrium barriers", Level::Intermediate, Kit::None, District::Midtown, prism_gates, prism_path);

        // --- 5. MAG-TRAM EXPRESS (Advanced — Skyline Transit Hub Ziplines, Pads & Swing Bar!) ---
        let t0 = self.glass_tower((5, 8), District::Industrial, Vec2::new(-320.0, -40.0), Vec2::new(15.0, 15.0), 46.0, false, 0.0, &mut self.rng(5, 1, 705));
        let t1 = self.glass_tower((5, 7), District::Industrial, Vec2::new(-320.0, -140.0), Vec2::new(15.0, 15.0), 34.0, true, 0.0, &mut self.rng(5, 2, 705));
        let t2 = self.glass_tower((5, 6), District::Industrial, Vec2::new(-320.0, -184.0), Vec2::new(15.0, 15.0), 34.0, false, 0.0, &mut self.rng(5, 3, 705));
        let t3 = self.glass_tower((5, 5), District::Construction, Vec2::new(-320.0, -240.0), Vec2::new(16.0, 16.0), 50.0, true, 0.0, &mut self.rng(5, 4, 705));
        // Long electric-cyan Mag-Rope Zipline t0 -> t1!
        self.add_zipline(Vec3::new(-320.0, 49.1, -56.0), Vec3::new(-320.0, 37.1, -128.0));
        // Horizontal Swing Bar t1 -> t2!
        self.add_swing_bar(Vec3::new(-320.0, 37.0, -159.0), Vec3::X, 3.4);
        // Cyan futuristic Launch Pad t2 -> t3!
        self.add_launch_pad(Vec3::new(-320.0, 34.0, -195.0), Vec3::new(-320.0, 50.0, -230.0), 4.5);
        let transit_path = vec![
            Waypoint::new(Vec3::new(-320.0, 46.0, -32.0), Leg::Run),
            Waypoint::new(Vec3::new(-320.0, 46.0, -56.0), Leg::Zip),
            Waypoint::new(Vec3::new(-320.0, 34.0, -134.0), Leg::Land),
            Waypoint::new(Vec3::new(-320.0, 34.0, -152.0), Leg::Run),
            Waypoint::new(Vec3::new(-320.0, 34.0, -174.0), Leg::SwingBar),
            Waypoint::new(Vec3::new(-320.0, 34.0, -195.0), Leg::Pad),
            Waypoint::new(Vec3::new(-320.0, 50.0, -230.0), Leg::Land),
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
        self.add_link(LinkKind::Pad, t2, t3, transit_path[5..=6].to_vec());
        self.add_course("Mag-Tram Express", "Ride cyan Mag-Rope ziplines, swing canyon bars and launch across Skyline Transit Hub", Level::Advanced, Kit::None, District::Industrial, transit_gates, transit_path);

        // --- 6. APEX ASCENT (Master — The Apex Monolith 228 m Futuristic Megatower Climb!) ---
        // Spiral stepped climb across the Apex Monolith's 6 gleaming white/glass terraces!
        let mut apex_path = vec![Waypoint::new(Vec3::new(0.0, 0.35, 58.0), Leg::Run)];
        let mut apex_gates = vec![Vec3::new(0.0, 0.35, 52.0)];
        let pads: [(Vec3, Vec3, f32); 6] = [
            (Vec3::new(0.0, 0.35, 45.0), Vec3::new(0.0, 26.0, 35.5), 9.0),
            (Vec3::new(36.0, 26.0, 0.0), Vec3::new(28.5, 56.0, 0.0), 10.0),
            (Vec3::new(0.0, 56.0, -28.5), Vec3::new(0.0, 90.0, -22.2), 11.0),
            (Vec3::new(-22.5, 90.0, 0.0), Vec3::new(-16.2, 130.0, 0.0), 12.0),
            (Vec3::new(0.0, 130.0, 16.5), Vec3::new(0.0, 178.0, 10.8), 13.0),
            (Vec3::new(11.0, 178.0, 0.0), Vec3::new(5.5, 228.0, 0.0), 14.0),
        ];
        for (i, (from, to, clr)) in pads.into_iter().enumerate() {
            self.add_launch_pad(from, to, clr);
            // Yellow climbable accent pipes alongside each launch stage!
            self.solids.push(Solid::cylinder(from.lerp(to, 0.5) + Vec3::new(2.2, 0.0, 2.2), 0.14, (to.y - from.y) * 0.5, Surface::RunnerYellow, Role::Decor));
            // Smooth corner waypoint on the terrace to run around the Monolith to the next launch pad!
            if i > 0 {
                let prev = pads[i - 1].1;
                let corner = Vec3::new(
                    if prev.x.abs() > 1.0 { prev.x } else { from.x },
                    prev.y,
                    if prev.z.abs() > 1.0 { prev.z } else { from.z },
                );
                apex_path.push(Waypoint::new(corner, Leg::Run));
            }
            apex_path.push(Waypoint::new(from, Leg::Pad));
            apex_path.push(Waypoint::new(to, Leg::Land));
            apex_gates.push(to);
            if i + 1 < apex_tiers.len() {
                self.add_link(LinkKind::Pad, apex_tiers[i], apex_tiers[i + 1], vec![Waypoint::new(from, Leg::Pad), Waypoint::new(to, Leg::Land)]);
            }
        }
        apex_path.push(Waypoint::new(Vec3::new(0.0, 228.0, -5.5), Leg::Run));
        apex_gates.push(Vec3::new(0.0, 228.0, -5.5));
        self.add_course("Apex Ascent", "Scale the 228 m stark-white Apex Monolith to the panoramic summit sky-garden", Level::Master, Kit::None, District::Spire, apex_gates, apex_path);

        // Ensure Construction district also has a spawn (at the northern end of Skyline Transit Hub).
        self.spawns.push(Spawn { pos: Vec3::new(-320.0, 50.15, -242.0), yaw: 0.0, district: District::Construction });

        // Add 2 Reborn Races & 2 Reborn Missions reusing verified courses so all boards work!
        for c in self.courses.iter().take(2).cloned() {
            self.races.push(Course { name: if c.name == "Zephyr Flow" { "Zephyr Grand Prix" } else { "Glass City Sprint" }, ..c });
        }
        let m1_path = self.courses[0].path.clone();
        self.missions.push(Mission {
            name: "Glass Runner Delivery",
            blurb: "Carry data across Zephyr Terrace sky-gardens without breaking stride",
            kind: MissionKind::Courier,
            level: Level::Novice,
            district: District::Starter,
            rules: MissionRules::default(),
            start: m1_path[0].pos,
            start_yaw: self.courses[0].start_yaw,
            tasks: vec![Task::Reach(m1_path.last().unwrap().pos, "Deliver data packet")],
            path: m1_path,
        });
        let m2_path = self.courses[2].path.clone();
        self.missions.push(Mission {
            name: "Canyon Momentum",
            blurb: "Chain horizontal Swing Bars through Anchor Glass Core",
            kind: MissionKind::Flow,
            level: Level::Intermediate,
            district: District::Downtown,
            rules: MissionRules::default(),
            start: m2_path[0].pos,
            start_yaw: self.courses[2].start_yaw,
            tasks: vec![Task::Chain(4)],
            path: m2_path,
        });
    }

    fn add_link(&mut self, kind: LinkKind, from: usize, to: usize, path: Vec<Waypoint>) {
        self.links.push(Link { kind, from, to, path });
    }

    #[allow(clippy::too_many_arguments)]
    fn add_course(&mut self, name: &'static str, blurb: &'static str, level: Level, kit: Kit, district: District, gates: Vec<Vec3>, path: Vec<Waypoint>) {
        let start_yaw = yaw_of(gates[0] - path[0].pos);
        self.spawns.push(Spawn { pos: path[0].pos + Vec3::Y * 0.12, yaw: start_yaw, district });
        self.courses.push(Course { name, blurb, level, kit, district, gates, start_yaw, path });
    }

    /// Populate the surrounding ~1.8 km futuristic skyline, coastal ocean, skybridges,
    /// additional glass atriums, rooftop sky-gardens, swing bars, wallrun billboards,
    /// and canyon grapple anchors across all 5 districts.
    fn populate_skyline(&mut self) {
        // Clean stark-white elevated coastal megacity deck & white stone promenades (the animated azure ocean sits at WATER via sky::flood).
        let deck = HALF_EXTENT + 20.0;
        self.box_tinted(Vec3::new(-deck, -2.0, -deck), Vec3::new(deck, 0.20, deck), Surface::Marble, Role::Ground, 0.12);
        // Crisp white coastal seawall rim + glowing cyan waterfront edge beacons.
        for s in [-1.0f32, 1.0] {
            self.box_tinted(Vec3::new(-deck, 0.2, s * deck - 1.2), Vec3::new(deck, 1.35, s * deck + 1.2), Surface::White, Role::Prop, 0.98);
            self.box_tinted(Vec3::new(s * deck - 1.2, 0.2, -deck), Vec3::new(s * deck + 1.2, 1.35, deck), Surface::White, Role::Prop, 0.98);
        }

        // Zones reserved for our hero courses & Apex Monolith so nothing ever collides with them!
        let reserved = |p: Vec2| -> bool {
            let hero_zones: [(Vec2, Vec2); 6] = [
                (Vec2::new(-105.0, -105.0), Vec2::new(105.0, 105.0)), // Apex Monolith
                (Vec2::new(-64.0, 224.0), Vec2::new(72.0, 408.0)),    // Zephyr Flow & Atrium Rush
                (Vec2::new(248.0, -120.0), Vec2::new(312.0, 74.0)),   // Swing Canyon
                (Vec2::new(530.0, -110.0), Vec2::new(592.0, 92.0)),   // Prism Billboards
                (Vec2::new(-354.0, -274.0), Vec2::new(-286.0, -8.0)), // Mag-Tram Express
                // Monorail track corridors
                (Vec2::new(-900.0, 206.0), Vec2::new(900.0, 224.0)),
            ];
            hero_zones.iter().any(|(lo, hi)| p.x > lo.x && p.x < hi.x && p.y > lo.y && p.y < hi.y)
                || (p.y + 250.0).abs() < 12.0
                || (p.x + 250.0).abs() < 12.0
                || (p.x - 250.0).abs() < 12.0
        };

        let mut atrium_count = 0usize;
        for bi in 1..(BLOCKS - 1) {
            for bj in 1..(BLOCKS - 1) {
                let c = block_center(bi, bj);
                let dist = District::of_block(bi, bj);
                if dist == District::Spire {
                    continue;
                }
                let mut r = self.rng(bi as i64, bj as i64, 777);
                let grid: &[(f32, f32)] = match dist {
                    District::Starter => &[(-22.0, -22.0), (22.0, -22.0), (-22.0, 22.0), (22.0, 22.0)],
                    _ => &[(-21.0, -21.0), (21.0, 21.0)],
                };
                for &(ox, oz) in grid {
                    let pos = c + Vec2::new(ox, oz);
                    if reserved(pos) {
                        continue;
                    }
                    let half = match dist {
                        District::Starter => Vec2::new(r.range(12.0, 15.0), r.range(12.0, 15.0)),
                        District::Downtown => Vec2::new(r.range(15.0, 19.0), r.range(15.0, 19.0)),
                        District::Midtown => Vec2::new(r.range(14.0, 18.0), r.range(14.0, 18.0)),
                        _ => Vec2::new(r.range(14.0, 18.0), r.range(14.0, 18.0)),
                    };
                    let roof = match dist {
                        District::Starter => r.range(18.0, 32.0),
                        District::Downtown => r.range(48.0, 108.0),
                        District::Midtown => r.range(34.0, 74.0),
                        District::Industrial | District::Construction => r.range(26.0, 56.0),
                        District::Spire => 40.0,
                    };
                    // Every ~14th non-reserved block gets an open-plan Glass Atrium Building!
                    if atrium_count < 12 && r.chance(0.08) && half.min_element() >= 13.5 && roof <= 44.0 {
                        self.glass_atrium_building((bi, bj), dist, pos, half, 0.2, roof);
                        atrium_count += 1;
                        continue;
                    }
                    let glass_heavy = match dist {
                        District::Downtown => r.chance(0.65),
                        District::Midtown => r.chance(0.55),
                        _ => r.chance(0.35),
                    };
                    let crown = if matches!(dist, District::Downtown | District::Midtown) && r.chance(0.45) {
                        r.range(16.0, 48.0)
                    } else {
                        0.0
                    };
                    self.glass_tower((bi, bj), dist, pos, half, roof, glass_heavy, crown, &mut r);

                    // Rooftop sky-gardens, minimalist trees, crimson flow rails & stashes!
                    if crown < 1.0 && r.chance(0.55) {
                        self.sky_garden(pos + Vec2::new(r.range(-3.0, 3.0), r.range(-3.0, 3.0)), Vec2::new(4.2, 3.0), roof, r.chance(0.75));
                    }
                    if r.chance(0.28) {
                        self.vault_rail(Vec3::new(pos.x, roof, pos.y + half.y * 0.45), Vec3::X, 2.8);
                    }
                    if r.chance(0.18) {
                        self.anchors.push(Vec3::new(pos.x + half.x + 8.0, roof + 7.5, pos.y));
                    }
                    if r.chance(0.10) && self.stashes.len() < 40 {
                        let rarity = if roof > 80.0 { Rarity::Epic } else if roof > 45.0 { Rarity::Rare } else { Rarity::Common };
                        self.stashes.push(Stash { pos: Vec3::new(pos.x, roof, pos.y), rarity });
                    }
                }
                // Connect some adjacent downtown/midtown towers with shimmering Glass Skybridges & Swing Bars!
                if matches!(dist, District::Downtown | District::Midtown) && !reserved(c) && r.chance(0.30) {
                    let y = r.range(36.0, 62.0);
                    if r.chance(0.55) {
                        self.glass_skybridge(Vec3::new(c.x - 16.0, y, c.y), Vec3::new(c.x + 16.0, y, c.y), 2.1);
                    } else {
                        self.add_swing_bar(Vec3::new(c.x, y + 3.0, c.y), Vec3::Z, 3.2);
                    }
                }
            }
        }

        // Distant gleaming futuristic spires are rendered by `shore::build_reborn` outside the playable deck.
    }
}

pub fn generate(seed: u64) -> City {
    let mut g = GlassGen::new(seed);
    let apex_tiers = g.build_apex_monolith();
    g.build_monorail();
    g.build_hero_routes(&apex_tiers);
    g.populate_skyline();
    g.courses.sort_by_key(|c| c.level);
    g.spawns.sort_by_key(|s| District::ALL.iter().position(|d| *d == s.district));

    let features = Features::new(g.pads, g.mats, g.zips)
        .with_anchors(g.anchors)
        .with_doors(g.doors)
        .with_bars(g.bars)
        .with_billboards(g.billboards);

    City {
        seed,
        mode: GameMode::Reborn,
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
    }
}
