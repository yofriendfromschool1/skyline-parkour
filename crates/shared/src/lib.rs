//! Everything the client and server must agree on: the city, the movement
//! rules, the wire protocol and the time-trial courses. No Bevy in here, so all
//! of it runs headless in `cargo test`.

pub mod bot;
pub mod city;
pub mod climate;
pub mod interp;
pub mod lessons;
pub mod loadout;
pub mod missions;
pub mod modes;
pub mod movement;
pub mod net;
pub mod pace;
pub mod progress;
pub mod protocol;
pub mod rng;
pub mod saved_pos;
pub mod traffic;
pub mod trials;
pub mod tricks;
pub mod world;

pub use glam;
pub use movement::{MoveInput, MoveState, PlayerSim, Tuning};
pub use world::{BoxWorld, CollisionWorld};

/// Top-level selectable game mode: classic realistic city + OG PARKOUR Legacy rules, or
/// futuristic Glass City + Mirror's Edge Catalyst / PARKOUR Reborn ruleset.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GameMode {
    #[default]
    Legacy,
    Reborn,
}

impl GameMode {
    pub const ALL: [Self; 2] = [Self::Legacy, Self::Reborn];

    pub fn label(self) -> &'static str {
        match self {
            Self::Legacy => "LEGACY",
            Self::Reborn => "REBORN",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::Legacy => "Classic City · OG PARKOUR Legacy Rules",
            Self::Reborn => "Glass City · Futuristic Catalyst / Reborn Flow",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "legacy" => Some(Self::Legacy),
            "reborn" => Some(Self::Reborn),
            _ => None,
        }
    }

    pub fn toggle(self) -> Self {
        match self {
            Self::Legacy => Self::Reborn,
            Self::Reborn => Self::Legacy,
        }
    }
}

/// Simulation rate of the movement controller.
pub const SIM_HZ: f64 = 120.0;
pub const SIM_DT: f32 = 1.0 / 120.0;
/// Seed used by both binaries unless told otherwise.
pub const DEFAULT_SEED: u64 = 20_26;
pub const DEFAULT_PORT: u16 = 7777;
