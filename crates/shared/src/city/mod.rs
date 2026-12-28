//! Deterministic city: the same seed gives the same skyline on every machine,
//! so the server only ever has to send eight bytes of map.

mod extras;
mod r#gen;
mod pieces;
mod props;
mod silhouette;
mod spire;

pub use extras::ORB;

use crate::bot::Waypoint;
use crate::world::{BoxWorld, Features, Role, Solid};
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

/// Blocks per side, and their spacing: a 1.2 km square.
pub const BLOCKS: i32 = 12;
pub const PITCH: f32 = 100.0;
pub const HALF_EXTENT: f32 = BLOCKS as f32 * PITCH * 0.5;
/// Middle of a block to its kerb. Between two of them run four lanes.
pub const KERB: f32 = 43.7;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum District {
    Starter,
    Downtown,
    Industrial,
    Spire,
}

impl District {
    pub const ALL: [District; 4] = [District::Starter, District::Downtown, District::Industrial, District::Spire];

    pub fn name(self) -> &'static str {
        match self {
            Self::Starter => "Starter Plaza",
            Self::Downtown => "Downtown",
            Self::Industrial => "Industrial",
            Self::Spire => "The Spire",
        }
    }

    pub fn of_block(i: i32, j: i32) -> Self {
        let mid = BLOCKS / 2;
        if (mid - 1..=mid).contains(&i) && (mid - 1..=mid).contains(&j) {
            return Self::Spire;
        }
        let c = block_center(i, j);
        // South third is the starter area, the north is split east/west.
        if c.y > c.x.abs() * 0.45 {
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

/// Time-trial course: rings to pass in order, plus a line known to work.
#[derive(Clone, Debug)]
pub struct Course {
    pub name: &'static str,
    pub blurb: &'static str,
    pub district: District,
    /// First entry is the start gate, last one the finish.
    pub gates: Vec<Vec3>,
    pub start_yaw: f32,
    pub path: Vec<Waypoint>,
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

/// A spinning fan on a rooftop unit. Decoration only.
#[derive(Clone, Copy, Debug)]
pub struct Fan {
    pub pos: Vec3,
    pub radius: f32,
}

pub struct City {
    pub seed: u64,
    pub fans: Vec<Fan>,
    pub trees: Vec<Tree>,
    pub stashes: Vec<Stash>,
    pub solids: Vec<Solid>,
    pub features: Features,
    pub buildings: Vec<Building>,
    pub links: Vec<Link>,
    pub courses: Vec<Course>,
    pub spawns: Vec<Spawn>,
}

impl City {
    pub fn generate(seed: u64) -> Self {
        r#gen::generate(seed)
    }

    pub fn world(&self) -> BoxWorld {
        BoxWorld::new(&self.solids)
    }

    pub fn spawn(&self, d: District) -> Spawn {
        *self.spawns.iter().find(|s| s.district == d).expect("every district has a spawn")
    }

    pub fn district_at(&self, p: Vec3) -> Option<District> {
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
