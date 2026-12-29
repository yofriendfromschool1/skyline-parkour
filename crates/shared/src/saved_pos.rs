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

/// TOML-safe serialized record omitting empty `None` slots (TOML forbids `None` in arrays).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct SavedSlotRecord {
    slot: u8,
    pos: [f32; 3],
    yaw: f32,
    pitch: f32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct SavedSlotsSerde {
    active: usize,
    entries: Vec<SavedSlotRecord>,
    /// Legacy full-array reader for backward compatibility when all 5 slots were filled.
    #[serde(default, skip_serializing)]
    slots: Vec<SavedPos>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "SavedSlotsSerde", into = "SavedSlotsSerde")]
pub struct SavedSlots {
    pub slots: [Option<SavedPos>; SAVE_SLOTS],
    pub active: usize,
}

impl From<SavedSlots> for SavedSlotsSerde {
    fn from(s: SavedSlots) -> Self {
        let mut entries = Vec::new();
        for (i, slot) in s.slots.into_iter().enumerate() {
            if let Some(sp) = slot {
                entries.push(SavedSlotRecord {
                    slot: i as u8,
                    pos: [sp.pos.x, sp.pos.y, sp.pos.z],
                    yaw: sp.yaw,
                    pitch: sp.pitch,
                });
            }
        }
        Self { active: s.active % SAVE_SLOTS, entries, slots: Vec::new() }
    }
}

impl From<SavedSlotsSerde> for SavedSlots {
    fn from(raw: SavedSlotsSerde) -> Self {
        let mut out = Self { slots: [None; SAVE_SLOTS], active: raw.active % SAVE_SLOTS };
        for (i, sp) in raw.slots.into_iter().take(SAVE_SLOTS).enumerate() {
            out.slots[i] = Some(sp);
        }
        for e in raw.entries {
            let idx = e.slot as usize;
            if idx < SAVE_SLOTS {
                out.slots[idx] = Some(SavedPos {
                    pos: Vec3::new(e.pos[0], e.pos[1], e.pos[2]),
                    yaw: e.yaw,
                    pitch: e.pitch,
                });
            }
        }
        out
    }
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
