//! Deterministic city: the same seed gives the same skyline on every machine,
//! so the server only ever has to send eight bytes of map.

mod courses;
mod districts;
mod dressing;
mod extras;
mod interiors;
mod lava;
mod r#gen;
mod pieces;
mod props;
mod reborn;
mod school;
mod silhouette;
mod spire;

pub use districts::QUAY;
pub use dressing::PLATES;
pub use extras::ORB;
pub use interiors::{Interior, Lamp, Rooms};

use crate::GameMode;
use crate::bot::Waypoint;
use crate::lessons::Stage;
use crate::missions::Mission;
use crate::loadout::{BackGear, Item, LeftGear, Loadout};
use crate::world::{BoxWorld, CollisionWorld, Door, Features, Role, Solid, Tag};
use glam::{Vec2, Vec3, Vec3Swizzles};
use serde::{Deserialize, Serialize};

/// Blocks per side, and their spacing: a 1.8 km square (Legacy).
pub const BLOCKS: i32 = 18;
pub const PITCH: f32 = 100.0;
pub const HALF_EXTENT: f32 = BLOCKS as f32 * PITCH * 0.5;
/// Playable core half-extent for Reborn endless Glass City (~2.2 km × 2.2 km).
pub const REBORN_HALF_EXTENT: f32 = 1100.0;
/// Middle of a block to its kerb. Between two of them run four lanes.
pub const KERB: f32 = 43.7;
/// Height of the water in the harbour.
pub const WATER: f32 = -1.4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum District {
    Starter,
    Downtown,
    Industrial,
    Spire,
    Midtown,
    Construction,
}

impl District {
    pub const ALL: [District; 6] = [District::Starter, District::Downtown, District::Industrial, District::Spire, District::Midtown, District::Construction];

    pub fn name(self) -> &'static str {
        match self {
            Self::Starter => "Starter Plaza",
            Self::Downtown => "Downtown",
            Self::Industrial => "Industrial Waterfront",
            Self::Spire => "The Spire",
            Self::Midtown => "Neon Midtown",
            Self::Construction => "Megatower Site",
        }
    }

    pub fn name_for(self, mode: GameMode) -> &'static str {
        match mode {
            GameMode::Legacy => self.name(),
            GameMode::Reborn => match self {
                Self::Starter => "Skyline Heights",
                Self::Downtown => "Glass Spire Core",
                Self::Midtown => "Billboard Canyon",
                Self::Industrial => "Omni Transit Hub",
                Self::Construction => "Helios Research",
                Self::Spire => "Helios Apex Spire",
            },
        }
    }

    pub fn of_block(i: i32, j: i32) -> Self {
        let mid = BLOCKS / 2;
        if (mid - 1..=mid).contains(&i) && (mid - 1..=mid).contains(&j) {
            return Self::Spire;
        }
        let c = block_center(i, j);
        // Sites up north and neon in the east. Of the rest, the south third is the starter
        // area, and the north is split east/west.
        if c.y < -600.0 && c.x.abs() < 400.0 {
            Self::Construction
        } else if c.x > 400.0 && c.y > -300.0 {
            Self::Midtown
        } else if c.y > c.x.abs() * 0.45 {
            Self::Starter
        } else if c.x > 0.0 {
            Self::Downtown
        } else {
            Self::Industrial
        }
    }
}

pub fn block_center(i: i32, j: i32) -> Vec2 {
    (Vec2::new(i as f32, j as f32) - (BLOCKS as f32 - 1.0) * 0.5) * PITCH
}

#[derive(Clone, Debug)]
pub struct Building {
    pub block: (i32, i32),
    pub district: District,
    /// Footprint in x/z.
    pub min: Vec2,
    pub max: Vec2,
    /// Walkable roof height.
    pub roof: f32,
    /// Half size of a tower standing on this roof, if any.
    pub tower: Option<f32>,
}

impl Building {
    pub fn center(&self) -> Vec2 {
        (self.min + self.max) * 0.5
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LinkKind {
    Jump,
    Climb,
    Scaffold,
    Chimney,
    Bridge,
    Crane,
    Wallrun,
    Zipline,
    Pad,
}

/// A connection the generator promises can be done, with the line that does it.
#[derive(Clone, Debug)]
pub struct Link {
    pub kind: LinkKind,
    /// Building indices; equal for climbs that stay on one tower.
    pub from: usize,
    pub to: usize,
    pub path: Vec<Waypoint>,
}

/// How much a course asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Level {
    Novice,
    Intermediate,
    Advanced,
    Master,
}

impl Level {
    pub const ALL: [Level; 4] = [Level::Novice, Level::Intermediate, Level::Advanced, Level::Master];

    pub fn name(self) -> &'static str {
        match self {
            Self::Novice => "Novice",
            Self::Intermediate => "Intermediate",
            Self::Advanced => "Advanced",
            Self::Master => "Master",
        }
    }
}

/// Gear a course cannot be done without.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kit {
    #[default]
    None,
    Winch,
    Rail,
    Glider,
}

impl Kit {
    pub fn name(self) -> &'static str {
        match self {
            Self::None => "Nothing",
            Self::Winch => LeftGear::Grappler.name(),
            Self::Rail => LeftGear::MagRail.name(),
            Self::Glider => BackGear::Glider.name(),
        }
    }

    /// Whether somebody wears what it takes.
    pub fn worn(self, l: &Loadout) -> bool {
        match self {
            Self::None => true,
            Self::Winch => l.left == LeftGear::Grappler,
            Self::Rail => l.left == LeftGear::MagRail,
            Self::Glider => l.back == BackGear::Glider,
        }
    }

    /// Put it on.
    pub fn wear(self, l: &mut Loadout) {
        match self {
            Self::None => {}
            Self::Winch => l.left = LeftGear::Grappler,
            Self::Rail => l.left = LeftGear::MagRail,
            Self::Glider => l.back = BackGear::Glider,
        }
    }
}

/// Time-trial course: rings to pass in order, plus a line known to work.
#[derive(Clone, Debug)]
pub struct Course {
    pub name: &'static str,
    pub blurb: &'static str,
    pub level: Level,
    pub kit: Kit,
    pub district: District,
    /// First entry is the start gate, last one the finish.
    pub gates: Vec<Vec3>,
    pub start_yaw: f32,
    pub path: Vec<Waypoint>,
}

/// Places at the start of a race.
pub const GRID: usize = 12;

impl Course {
    /// Where the runner with this number stands before a race: rows of four behind the
    /// first ring.
    pub fn grid(&self, k: usize) -> Vec3 {
        let ahead = crate::movement::look_flat(self.start_yaw);
        let right = Vec3::new(-ahead.z, 0.0, ahead.x);
        let (row, col) = ((k % GRID / 4) as f32, (k % 4) as f32 - 1.5);
        self.path[0].pos - ahead * (row * 1.5 - 1.2) + right * col * 1.25
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Rarity {
    Common,
    Rare,
    Epic,
}

/// A tree in its planter by the road: foot of the trunk, and how large it is.
#[derive(Clone, Copy, Debug)]
pub struct Tree {
    pub pos: Vec3,
    pub size: f32,
}

/// A hidden stash bag. `pos` is the surface it sits on.
#[derive(Clone, Copy, Debug)]
pub struct Stash {
    pub pos: Vec3,
    pub rarity: Rarity,
}

#[derive(Clone, Copy, Debug)]
pub struct Spawn {
    pub pos: Vec3,
    pub yaw: f32,
    pub district: District,
}

/// A spinning fan on a rooftop unit. When `updraft` is true, creates a vertical lift column.
#[derive(Clone, Copy, Debug)]
pub struct Fan {
    pub pos: Vec3,
    pub radius: f32,
    pub updraft: bool,
}

/// Sleek elevated futuristic mag-tram gliding silently along Glass City monorail tracks.
#[derive(Clone, Copy, Debug)]
pub struct MagTram {
    pub a: Vec3,
    pub b: Vec3,
    pub speed: f32,
    pub phase: f32,
}

impl MagTram {
    /// Full deterministic tram state at world time `clock`: `(center_pos, travel_dir, velocity)`.
    pub fn state_at(&self, clock: f64) -> (Vec3, Vec3, Vec3) {
        let span = self.b - self.a;
        let len = span.length().max(1.0);
        let cycle = ((clock * self.speed as f64 / len as f64) + self.phase as f64).rem_euclid(2.0) as f32;
        let dcycle_dt = self.speed / len;
        let (t, dt_dt) = if cycle <= 1.0 { (cycle, dcycle_dt) } else { (2.0 - cycle, -dcycle_dt) };
        // Smooth ease-in/out near terminal stations while cruising steadily across the city.
        let s = t * t * (3.0 - 2.0 * t);
        let ds_dt = 6.0 * t * (1.0 - t) * dt_dt;
        let pos = self.a + span * s;
        let vel = span * ds_dt;
        let travel_dir = if vel.length_squared() > 1e-4 { vel.normalize() } else { self.dir() };
        (pos, travel_dir, vel)
    }

    /// Smoothly gliding position along the elevated monorail track at world time `clock`.
    pub fn pos_at(&self, clock: f64) -> Vec3 {
        self.state_at(clock).0
    }

    pub fn dir(&self) -> Vec3 {
        (self.b - self.a).normalize_or(Vec3::NEG_Z)
    }

    /// Three solid articulated monorail cars with flat walkable roof exactly at `pos.y + 2.90`.
    pub fn solids_at(&self, clock: f64) -> [Solid; 3] {
        let pos = self.pos_at(clock);
        let dir = self.dir();
        let rot = glam::Quat::from_rotation_y(dir.x.atan2(dir.z));
        [-1.0f32, 0.0, 1.0].map(|car| {
            Solid::block(
                pos + dir * (car * 11.6) + Vec3::Y * 1.52,
                Vec3::new(1.55, 1.38, 5.25),
                crate::world::Surface::White,
                Role::Route,
            )
            .rotated(rot)
        })
    }

    /// Lethal front/side collision test for a runner against the moving 3-car train.
    /// Landing cleanly on top (`up >= 2.62`) is strictly safe for roof-riding.
    pub fn hit_at(&self, clock: f64, feet: Vec3, radius: f32, height: f32) -> Option<Vec3> {
        let (pos, _, vel) = self.state_at(clock);
        if vel.length() <= 3.5 {
            return None;
        }
        let dir = self.dir();
        let right = Vec3::new(dir.z, 0.0, -dir.x);
        let d = feet - pos;
        let along = d.dot(dir);
        let side = d.dot(right);
        let up = feet.y - pos.y;
        (along.abs() < 17.5 + radius && side.abs() < 1.60 + radius && up + height > 0.25 && up < 2.62).then_some(vel)
    }
}

pub struct City {
    pub seed: u64,
    pub mode: GameMode,
    pub is_lava_map: bool,
    pub lava_summit: Option<Vec3>,
    pub fans: Vec<Fan>,
    pub trams: Vec<MagTram>,
    pub trees: Vec<Tree>,
    pub stashes: Vec<Stash>,
    pub solids: Vec<Solid>,
    pub features: Features,
    pub buildings: Vec<Building>,
    pub links: Vec<Link>,
    pub courses: Vec<Course>,
    /// Lines to race each other on.
    pub races: Vec<Course>,
    pub missions: Vec<Mission>,
    pub stages: Vec<Stage>,
    pub spawns: Vec<Spawn>,
    /// Houses one can go into.
    pub interiors: Vec<Interior>,
}

impl City {
    pub fn generate(seed: u64) -> Self {
        Self::generate_mode(seed, GameMode::Legacy)
    }

    pub fn generate_mode(seed: u64, mode: GameMode) -> Self {
        match mode {
            GameMode::Legacy => r#gen::generate(seed),
            GameMode::Reborn => reborn::generate(seed),
        }
    }

    /// Generate the dedicated **Floor Is Lava** vertical-ascent gauntlet map for `mode`.
    pub fn generate_lava(seed: u64, mode: GameMode) -> Self {
        lava::generate(seed, mode)
    }

    pub fn district_name(&self, d: District) -> &'static str {
        d.name_for(self.mode)
    }

    pub fn world(&self) -> BoxWorld {
        let leaves: Vec<Solid> = self.features.doors.iter().map(Door::leaf).collect();
        let shut = leaves.iter().enumerate().map(|(i, s)| (s, Tag::Leaf(i as u16)));
        BoxWorld::tagged(self.solids.iter().map(|s| (s, if s.clutter() { Tag::Clutter } else { Tag::Fixed })).chain(shut), leaves.len())
    }

    /// The house somebody is in, if they are in one.
    pub fn house_at(&self, p: Vec3) -> Option<usize> {
        self.interiors.iter().position(|i| p.cmpgt(i.min + Vec3::new(0.05, -1.0, 0.05)).all() && p.cmplt(i.max - Vec3::new(0.05, 0.25, 0.05)).all())
    }

    pub fn spawn(&self, d: District) -> Spawn {
        *self.spawns.iter().find(|s| s.district == d).expect("every district has a spawn")
    }

    pub fn district_at(&self, p: Vec3) -> Option<District> {
        if self.is_lava_map {
            return (p.x * p.x + p.z * p.z <= 345.0 * 345.0).then_some(District::Spire);
        }
        if self.mode == GameMode::Reborn {
            if p.x.abs() > REBORN_HALF_EXTENT + 40.0 || p.z.abs() > REBORN_HALF_EXTENT + 40.0 {
                return None;
            }
            return Some(if p.x.abs() < 140.0 && p.z.abs() < 140.0 {
                District::Spire
            } else if p.z > 220.0 && p.x.abs() < 420.0 {
                District::Starter
            } else if p.x > 260.0 && p.z < 180.0 && p.z > -360.0 {
                District::Midtown
            } else if p.z < -360.0 {
                District::Construction
            } else if p.x < -140.0 {
                District::Industrial
            } else {
                District::Downtown
            });
        }
        let b = (Vec2::new(p.x, p.z) / PITCH + BLOCKS as f32 * 0.5).floor();
        let ok = |v: f32| (0.0..BLOCKS as f32).contains(&v);
        (ok(b.x) && ok(b.y)).then(|| District::of_block(b.x as i32, b.y as i32))
    }

    /// Order-independent digest, used to check client and server agree.
    pub fn fingerprint(&self) -> u64 {
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        for s in self.solids.iter().filter(|s| s.role != Role::Decor) {
            for v in s.center.to_array().into_iter().chain(s.half.to_array()) {
                h = (h ^ (v * 256.0).round() as i64 as u64).wrapping_mul(0x100_0000_01b3);
            }
        }
        h
    }
}

/// Place a clean, framed breakable glass vestibule pane near Starter Plaza (clear of all
/// course/link lanes!) so runners can smash straight through glass within seconds of spawning
/// in both Legacy and Reborn.
pub(crate) fn place_starter_glass(
    solids: &mut Vec<Solid>,
    doors: &mut Vec<Door>,
    spawn: Spawn,
    courses: &[Course],
    links: &[Link],
    world_check: &BoxWorld,
) {
    let raw_fwd = Vec3::new(-spawn.yaw.sin(), 0.0, -spawn.yaw.cos()).normalize_or(Vec3::NEG_Z);
    // Snap to nearest cardinal axis so `Door::leaf()` (axis-aligned glass pane) and its steel
    // frame align seamlessly without diagonal overlap!
    let fwd = if raw_fwd.x.abs() >= raw_fwd.z.abs() {
        Vec3::new(raw_fwd.x.signum(), 0.0, 0.0)
    } else {
        Vec3::new(0.0, 0.0, raw_fwd.z.signum())
    };
    let right = Vec3::new(fwd.z, 0.0, -fwd.x);
    let (hw, h) = (1.35, 2.75);
    let seg_clear = |base: Vec3| -> bool {
        let p = base.xz();
        let away = |wp: Vec3| (wp.y - base.y).abs() > 4.0 || wp.xz().distance(p) > 5.0;
        let line_clear = |wps: &[Waypoint]| {
            wps.iter().all(|w| away(w.pos))
                && wps.windows(2).all(|w| {
                    if (w[0].pos.y - base.y).abs() > 4.0 && (w[1].pos.y - base.y).abs() > 4.0 {
                        return true;
                    }
                    let (a, b) = (w[0].pos.xz(), w[1].pos.xz());
                    let ab = b - a;
                    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-4)).clamp(0.0, 1.0);
                    (a + ab * t).distance(p) > 4.8
                })
        };
        courses.iter().all(|c| line_clear(&c.path)) && links.iter().all(|l| line_clear(&l.path))
    };
    // Try candidate spots beside/ahead of spawn on flat solid ground, strictly clear of routes.
    let offsets = [
        right * 8.0,
        -right * 8.0,
        fwd * 6.0 + right * 8.5,
        fwd * 6.0 - right * 8.5,
        fwd * 10.0 + right * 8.0,
        fwd * 10.0 - right * 8.0,
        -fwd * 6.0 + right * 7.5,
        -fwd * 6.0 - right * 7.5,
        right * 11.5,
        -right * 11.5,
        -fwd * 9.0,
        fwd * 14.0 + right * 9.0,
        fwd * 14.0 - right * 9.0,
        fwd * 18.0 + right * 6.0,
        fwd * 18.0 - right * 6.0,
    ];
    for off in offsets {
        let probe = spawn.pos + off + Vec3::Y * 2.5;
        let Some(floor) = world_check.cast_ray(probe, Vec3::NEG_Y, 6.0) else { continue };
        if floor.normal.y < 0.9 || (floor.point.y - spawn.pos.y).abs() > 1.5 {
            continue;
        }
        let base = floor.point;
        if !seg_clear(base) {
            continue;
        }
        let stand = crate::world::Capsule { radius: 0.45, height: 1.9 };
        let clear_both_sides = [-1.8f32, -0.9, 0.0, 0.9, 1.8].iter().all(|k| {
            let p = base + fwd * *k + Vec3::Y * 0.05;
            !world_check.overlaps(stand, p)
                && world_check.cast_ray(p + Vec3::Y * 0.3, Vec3::NEG_Y, 0.6).is_some_and(|r| r.normal.y > 0.85)
        });
        let clear_posts = [-1.0f32, 1.0].iter().all(|s| {
            let p = base + right * (*s * (hw + 0.14)) + Vec3::Y * 0.05;
            !world_check.overlaps(stand, p)
                && world_check.cast_ray(p + Vec3::Y * 0.3, Vec3::NEG_Y, 0.6).is_some_and(|r| r.normal.y > 0.85)
        });
        if !clear_both_sides || !clear_posts {
            continue;
        }
        let rot = glam::Quat::from_rotation_y(f32::atan2(fwd.x, fwd.z));
        // Slim dark steel frame flanking the breakable glass pane.
        for s in [-1.0f32, 1.0] {
            solids.push(
                Solid::block(
                    base + right * s * (hw + 0.14) + Vec3::Y * (h * 0.5),
                    Vec3::new(0.14, h * 0.5 + 0.08, 0.16),
                    crate::world::Surface::Metal,
                    Role::Prop,
                )
                .rotated(rot)
                .tinted(0.18),
            );
        }
        solids.push(
            Solid::block(
                base + Vec3::Y * (h + 0.12),
                Vec3::new(hw + 0.28, 0.12, 0.18),
                crate::world::Surface::Metal,
                Role::Prop,
            )
            .rotated(rot)
            .tinted(0.18),
        );
        doors.push(Door {
            pos: base,
            normal: fwd,
            half_width: hw,
            height: h,
            kind: crate::world::DoorKind::Pane,
        });
        return;
    }
}
