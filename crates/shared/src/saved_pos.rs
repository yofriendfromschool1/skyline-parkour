//! Five-slot saved positions with strict continuous grounded requirement (0.5 s).
//!
//! Slots are stored per `(GameMode, seed)` inside `Progress`, persist across runs, and
//! cleanly reset velocity, fall risk, and active air charges on load. Loading a position
//! strictly cancels any active competitive run (Time Trial, Mission, or Race).

use crate::movement::PlayerSim;
use glam::Vec3;
use serde::{Deserialize, Serialize};

/// Number of independent saved position slots per mode & seed.
pub const SAVE_SLOTS: usize = 5;
/// Required continuous time standing on solid walkable ground before saving is permitted.
pub const SAVE_GROUND_MIN: f32 = 0.50;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedPos {
    pub pos: Vec3,
    pub yaw: f32,
    pub pitch: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SaveReject {
    Airborne,
    MovingVehicle,
    GroundedTooShort { have: f32, need: f32 },
}

impl SaveReject {
    pub fn message(self) -> &'static str {
        match self {
            Self::Airborne | Self::GroundedTooShort { .. } => "Stand grounded for 0.5s to save",
            Self::MovingVehicle => "Cannot save on a moving vehicle",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedSlots {
    pub slots: [Option<SavedPos>; SAVE_SLOTS],
    pub active: usize,
}

impl Default for SavedSlots {
    fn default() -> Self {
        Self { slots: [None; SAVE_SLOTS], active: 0 }
    }
}

impl SavedSlots {
    pub fn save(&mut self, slot: usize, sim: &PlayerSim) -> Result<SavedPos, SaveReject> {
        if !sim.grounded {
            return Err(SaveReject::Airborne);
        }
        if sim.riding().is_some() {
            return Err(SaveReject::MovingVehicle);
        }
        if sim.grounded_time + 1e-4 < SAVE_GROUND_MIN {
            return Err(SaveReject::GroundedTooShort { have: sim.grounded_time, need: SAVE_GROUND_MIN });
        }
        let idx = slot % SAVE_SLOTS;
        let saved = SavedPos { pos: sim.pos, yaw: sim.yaw, pitch: sim.pitch };
        self.slots[idx] = Some(saved);
        self.active = idx;
        Ok(saved)
    }

    pub fn get(&self, slot: usize) -> Option<SavedPos> {
        self.slots.get(slot % SAVE_SLOTS).copied().flatten()
    }

    pub fn clear(&mut self, slot: usize) {
        self.slots[slot % SAVE_SLOTS] = None;
    }

    pub fn filled_count(&self) -> usize {
        self.slots.iter().filter(|s| s.is_some()).count()
    }

    /// Teleport the runner to a saved slot, zeroing velocity, fall risk, and active air charges.
    pub fn load(&self, slot: usize, sim: &mut PlayerSim) -> Option<SavedPos> {
        let saved = self.get(slot)?;
        sim.teleport(saved.pos, saved.yaw);
        sim.pitch = saved.pitch;
        sim.grounded_time = 0.0;
        Some(saved)
    }
}
