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
pub mod movement;
pub mod net;
pub mod pace;
pub mod progress;
pub mod protocol;
pub mod rng;
pub mod traffic;
pub mod trials;
pub mod tricks;
pub mod world;

pub use glam;
pub use movement::{MoveInput, MoveState, PlayerSim, Tuning};
pub use world::{BoxWorld, CollisionWorld};

/// Simulation rate of the movement controller.
pub const SIM_HZ: f64 = 120.0;
pub const SIM_DT: f32 = 1.0 / 120.0;
/// Seed used by both binaries unless told otherwise.
pub const DEFAULT_SEED: u64 = 20_26;
pub const DEFAULT_PORT: u16 = 7777;
