//! Playable competitive & social modes: **Tag** (Classic & Infection), **Hide & Seek**
//! (bounded arena, 30 s hide veil, 35 s proximity pulses), and **Ranked** (persistent
//! Legacy & Reborn ELO across 7 tiers with strict fair-play lockout).
//!
//! Works identically offline (Solo vs. `ModeBot` real-physics parkour AI) and
//! authoritatively over UDP multiplayer (`PROTOCOL = 15`).

use crate::GameMode;
use crate::movement::{MoveInput, PlayerSim, Tuning, yaw_of};
use crate::world::{CollisionWorld, Features};
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

pub const TAG_ROUND_SECS: f32 = 180.0;
pub const TAG_RADIUS: f32 = 1.4;
pub const TAG_IMMUNITY: f32 = 1.5;
pub const IT_PACE_BOOST: f32 = 1.06;

pub const HIDE_SECS: f32 = 30.0;
pub const SEEK_SECS: f32 = 210.0;
pub const PULSE_INTERVAL: f32 = 35.0;
pub const CAPTURE_RADIUS: f32 = 1.6;
pub const ARENA_RADIUS: f32 = 220.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TagVariant {
    #[default]
    Classic,
    Infection,
}

impl TagVariant {
    pub fn label(self) -> &'static str {
        match self {
            Self::Classic => "Classic Tag",
            Self::Infection => "Infection Tag",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RankedKind {
    SoloTrial(usize),
    MatchRace,
    MatchTag,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ActivityMode {
    #[default]
    FreeRoam,
    Tag(TagVariant),
    HideAndSeek { player_seeker: bool },
    Ranked(RankedKind),
}

impl ActivityMode {
    pub fn is_ranked(self) -> bool {
        matches!(self, Self::Ranked(_))
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::FreeRoam => "Free Roam",
            Self::Tag(v) => v.label(),
            Self::HideAndSeek { player_seeker: true } => "Hide & Seek (Seeker)",
            Self::HideAndSeek { player_seeker: false } => "Hide & Seek (Hider)",
            Self::Ranked(RankedKind::SoloTrial(_)) => "Ranked Trial",
            Self::Ranked(RankedKind::MatchRace) => "Ranked Race",
            Self::Ranked(RankedKind::MatchTag) => "Ranked Tag",
        }
    }
}

// --- Ranked ELO & Tiers ----------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum RankTier {
    #[default]
    Bronze = 0,
    Silver = 1,
    Gold = 2,
    Platinum = 3,
    Diamond = 4,
    Master = 5,
    SkylineApex = 6,
}

impl RankTier {
    pub const ALL: [Self; 7] = [
        Self::Bronze,
        Self::Silver,
        Self::Gold,
        Self::Platinum,
        Self::Diamond,
        Self::Master,
        Self::SkylineApex,
    ];

    pub fn from_u8(v: u8) -> Self {
        Self::ALL.get(v as usize).copied().unwrap_or(Self::Bronze)
    }

    pub fn tier_of(elo: u32) -> Self {
        match elo {
            0..=949 => Self::Bronze,
            950..=1099 => Self::Silver,
            1100..=1299 => Self::Gold,
            1300..=1499 => Self::Platinum,
            1500..=1749 => Self::Diamond,
            1750..=1999 => Self::Master,
            _ => Self::SkylineApex,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Bronze => "Bronze",
            Self::Silver => "Silver",
            Self::Gold => "Gold",
            Self::Platinum => "Platinum",
            Self::Diamond => "Diamond",
            Self::Master => "Master",
            Self::SkylineApex => "Skyline Apex",
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            Self::Bronze => "BRZ",
            Self::Silver => "SLV",
            Self::Gold => "GLD",
            Self::Platinum => "PLT",
            Self::Diamond => "DMD",
            Self::Master => "MST",
            Self::SkylineApex => "APX",
        }
    }

    pub fn elo_bounds(self) -> (u32, u32) {
        match self {
            Self::Bronze => (400, 949),
            Self::Silver => (950, 1099),
            Self::Gold => (1100, 1299),
            Self::Platinum => (1300, 1499),
            Self::Diamond => (1500, 1749),
            Self::Master => (1750, 1999),
            Self::SkylineApex => (2000, 3000),
        }
    }
}

/// Persistent competitive ratings stored inside `Progress` (`profile.toml`).
/// Plain integer fields only — strictly TOML-safe (ZERO `Option` arrays).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RankedProfile {
    pub legacy_elo: u32,
    pub reborn_elo: u32,
    pub legacy_matches: u32,
    pub reborn_matches: u32,
    pub legacy_wins: u32,
    pub reborn_wins: u32,
}

impl Default for RankedProfile {
    fn default() -> Self {
        Self {
            legacy_elo: 1000,
            reborn_elo: 1000,
            legacy_matches: 0,
            reborn_matches: 0,
            legacy_wins: 0,
            reborn_wins: 0,
        }
    }
}

impl RankedProfile {
    pub fn elo(&self, mode: GameMode) -> u32 {
        match mode {
            GameMode::Legacy => self.legacy_elo,
            GameMode::Reborn => self.reborn_elo,
        }
    }

    pub fn tier(&self, mode: GameMode) -> RankTier {
        RankTier::tier_of(self.elo(mode))
    }

    pub fn matches(&self, mode: GameMode) -> u32 {
        match mode {
            GameMode::Legacy => self.legacy_matches,
            GameMode::Reborn => self.reborn_matches,
        }
    }

    pub fn wins(&self, mode: GameMode) -> u32 {
        match mode {
            GameMode::Legacy => self.legacy_wins,
            GameMode::Reborn => self.reborn_wins,
        }
    }

    /// Standard Elo adjustment (`K = 32`), clamped to `400..=3000`.
    pub fn apply_match(&mut self, mode: GameMode, opponent_elo: u32, score: f32) -> i32 {
        let cur = self.elo(mode) as f32;
        let expected = 1.0 / (1.0 + 10.0f32.powf((opponent_elo as f32 - cur) / 400.0));
        let delta = (32.0 * (score.clamp(0.0, 1.0) - expected)).round() as i32;
        let next = (cur as i32 + delta).clamp(400, 3000) as u32;
        let actual_delta = next as i32 - cur as i32;
        match mode {
            GameMode::Legacy => {
                self.legacy_elo = next;
                self.legacy_matches += 1;
                if score >= 0.99 {
                    self.legacy_wins += 1;
                }
            }
            GameMode::Reborn => {
                self.reborn_elo = next;
                self.reborn_matches += 1;
                if score >= 0.99 {
                    self.reborn_wins += 1;
                }
            }
        }
        actual_delta
    }

    /// Solo Ranked Trial rating adjustment comparing run time against dynamic tier par time.
    pub fn apply_solo_trial(&mut self, mode: GameMode, par_ms: u32, run_ms: u32) -> i32 {
        let ratio = run_ms.max(1) as f32 / par_ms.max(1) as f32;
        let score = if ratio <= 0.85 {
            1.0
        } else if ratio <= 1.0 {
            0.78
        } else if ratio <= 1.15 {
            0.50
        } else {
            0.15
        };
        // Virtual opponent scales gently with the runner's current rating.
        let opp = (self.elo(mode) as i32 + if ratio <= 1.0 { 40 } else { -20 }).clamp(400, 3000) as u32;
        self.apply_match(mode, opp, score)
    }
}

// --- Tag Match -------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TagPlayer {
    pub id: u16,
    pub name: String,
    pub pos: Vec3,
    pub is_it: bool,
    pub immunity: f32,
    pub it_secs: f32,
    pub tags: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TagMatch {
    pub variant: TagVariant,
    pub ranked: bool,
    pub time_left: f32,
    pub finished: bool,
    pub winner: String,
    pub players: Vec<TagPlayer>,
    pub last_tag_event: Option<(u16, u16)>,
}

impl TagMatch {
    pub fn new(variant: TagVariant, ranked: bool, players: Vec<(u16, String, Vec3)>, initial_it: u16) -> Self {
        let list = players
            .into_iter()
            .map(|(id, name, pos)| TagPlayer {
                id,
                name,
                pos,
                is_it: id == initial_it,
                immunity: 0.0,
                it_secs: 0.0,
                tags: 0,
            })
            .collect();
        Self {
            variant,
            ranked,
            time_left: TAG_ROUND_SECS,
            finished: false,
            winner: String::new(),
            players: list,
            last_tag_event: None,
        }
    }

    pub fn is_it(&self, id: u16) -> bool {
        self.players.iter().any(|p| p.id == id && p.is_it)
    }

    pub fn update_pos(&mut self, id: u16, pos: Vec3) {
        if let Some(p) = self.players.iter_mut().find(|p| p.id == id) {
            p.pos = pos;
        }
    }

    pub fn step(&mut self, dt: f32) -> Option<(u16, u16)> {
        self.last_tag_event = None;
        if self.finished {
            return None;
        }
        self.time_left = (self.time_left - dt).max(0.0);
        for p in &mut self.players {
            p.immunity = (p.immunity - dt).max(0.0);
            if p.is_it {
                p.it_secs += dt;
            }
        }

        // Check tag transfers / infections (`1.4 m` lunge radius, `1.5 s` tag-back immunity).
        let n = self.players.len();
        'tag_check: for i in 0..n {
            if !self.players[i].is_it || self.players[i].immunity > 0.0 {
                continue;
            }
            for j in 0..n {
                if i == j || self.players[j].is_it || self.players[j].immunity > 0.0 {
                    continue;
                }
                if self.players[i].pos.distance(self.players[j].pos) <= TAG_RADIUS {
                    let from_id = self.players[i].id;
                    let to_id = self.players[j].id;
                    self.players[i].tags += 1;
                    self.players[i].immunity = TAG_IMMUNITY;
                    match self.variant {
                        TagVariant::Classic => {
                            self.players[i].is_it = false;
                            self.players[j].is_it = true;
                        }
                        TagVariant::Infection => {
                            self.players[j].is_it = true;
                            self.players[j].immunity = TAG_IMMUNITY;
                        }
                    }
                    self.last_tag_event = Some((from_id, to_id));
                    break 'tag_check;
                }
            }
        }

        // Check end conditions.
        if self.variant == TagVariant::Infection && self.players.len() > 1 && self.players.iter().all(|p| p.is_it) {
            self.finished = true;
            self.winner = self
                .players
                .iter()
                .max_by_key(|p| p.tags)
                .map(|p| format!("Taggers ({} top)", p.name))
                .unwrap_or_else(|| "Taggers".into());
        } else if self.time_left <= 0.0 {
            self.finished = true;
            self.winner = match self.variant {
                TagVariant::Classic => self
                    .players
                    .iter()
                    .min_by(|a, b| a.it_secs.total_cmp(&b.it_secs))
                    .map(|p| p.name.clone())
                    .unwrap_or_default(),
                TagVariant::Infection => {
                    let survivors = self.players.iter().filter(|p| !p.is_it).count();
                    if survivors > 0 { format!("Survivors ({survivors} left)") } else { "Taggers".into() }
                }
            };
        }
        self.last_tag_event
    }

    pub fn snapshot(&self, elo_delta: i32) -> ModeSnapshot {
        let it_ids: Vec<u16> = self.players.iter().filter(|p| p.is_it).map(|p| p.id).collect();
        let survivors = self.players.iter().filter(|p| !p.is_it).count();
        let score_line = match self.variant {
            TagVariant::Classic => self
                .players
                .iter()
                .min_by(|a, b| a.it_secs.total_cmp(&b.it_secs))
                .map(|p| format!("Leader: {} ({:.0}s IT)", p.name, p.it_secs))
                .unwrap_or_default(),
            TagVariant::Infection => format!("{survivors} survivors left"),
        };
        ModeSnapshot {
            kind: if self.ranked {
                SnapKind::RankedTag
            } else {
                match self.variant {
                    TagVariant::Classic => SnapKind::TagClassic,
                    TagVariant::Infection => SnapKind::TagInfection,
                }
            },
            phase: if self.finished { SnapPhase::Finished } else { SnapPhase::Active },
            time_left_ms: (self.time_left * 1000.0).round() as u32,
            it_ids,
            caught_ids: Vec::new(),
            pulse_tier: PulseTier::None,
            pulse_dist_m: 0,
            pulse_seq: 0,
            score_line,
            elo_delta,
            winner: self.winner.clone(),
        }
    }
}

// --- Hide & Seek Match -----------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PulseTier {
    #[default]
    None,
    Freezing,
    Cold,
    Warm,
    Hot,
}

impl PulseTier {
    pub fn from_dist(d: f32) -> Self {
        if d < 30.0 {
            Self::Hot
        } else if d < 65.0 {
            Self::Warm
        } else if d < 110.0 {
            Self::Cold
        } else {
            Self::Freezing
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Freezing => "FREEZING",
            Self::Cold => "COLD",
            Self::Warm => "WARM",
            Self::Hot => "HOT!",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum HideSeekPhase {
    #[default]
    Hide,
    Seek,
    Finished,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HideSeekPlayer {
    pub id: u16,
    pub name: String,
    pub pos: Vec3,
    pub is_seeker: bool,
    pub caught: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HideSeekMatch {
    pub center: Vec3,
    pub radius: f32,
    pub phase: HideSeekPhase,
    pub time_left: f32,
    pub pulse_timer: f32,
    pub pulse_seq: u32,
    pub pulse_tier: PulseTier,
    pub pulse_dist_m: f32,
    pub winner: String,
    pub players: Vec<HideSeekPlayer>,
}

impl HideSeekMatch {
    pub fn new(center: Vec3, players: Vec<(u16, String, Vec3)>, seeker_id: u16) -> Self {
        let list = players
            .into_iter()
            .map(|(id, name, pos)| HideSeekPlayer {
                id,
                name,
                pos,
                is_seeker: id == seeker_id,
                caught: false,
            })
            .collect();
        Self {
            center,
            radius: ARENA_RADIUS,
            phase: HideSeekPhase::Hide,
            time_left: HIDE_SECS,
            pulse_timer: PULSE_INTERVAL,
            pulse_seq: 0,
            pulse_tier: PulseTier::None,
            pulse_dist_m: 0.0,
            winner: String::new(),
            players: list,
        }
    }

    pub fn seeker_veiled(&self, id: u16) -> bool {
        self.phase == HideSeekPhase::Hide && self.players.iter().any(|p| p.id == id && p.is_seeker)
    }

    pub fn update_pos(&mut self, id: u16, pos: Vec3) {
        if let Some(p) = self.players.iter_mut().find(|p| p.id == id) {
            if self.phase == HideSeekPhase::Hide && p.is_seeker {
                p.pos = self.center;
            } else {
                p.pos = pos;
            }
        }
    }

    /// Returns `(pulse_fired, captured_id)`.
    pub fn step(&mut self, dt: f32) -> (bool, Option<u16>) {
        if self.phase == HideSeekPhase::Finished {
            return (false, None);
        }
        self.time_left = (self.time_left - dt).max(0.0);
        if self.phase == HideSeekPhase::Hide {
            if self.time_left <= 0.0 {
                self.phase = HideSeekPhase::Seek;
                self.time_left = SEEK_SECS;
                self.pulse_timer = PULSE_INTERVAL;
            }
            return (false, None);
        }

        // Seek phase: 35 s proximity pulse.
        let mut pulsed = false;
        self.pulse_timer -= dt;
        if self.pulse_timer <= 0.0 {
            self.pulse_timer += PULSE_INTERVAL;
            self.pulse_seq = self.pulse_seq.wrapping_add(1);
            pulsed = true;
            let mut nearest = f32::INFINITY;
            for s in self.players.iter().filter(|p| p.is_seeker || p.caught) {
                for h in self.players.iter().filter(|p| !p.is_seeker && !p.caught) {
                    nearest = nearest.min(s.pos.distance(h.pos));
                }
            }
            if nearest.is_finite() {
                self.pulse_dist_m = nearest;
                self.pulse_tier = PulseTier::from_dist(nearest);
            }
        }

        // Check `1.6 m` capture.
        let mut captured = None;
        let seekers: Vec<Vec3> = self.players.iter().filter(|p| p.is_seeker || p.caught).map(|p| p.pos).collect();
        for p in &mut self.players {
            if p.is_seeker || p.caught {
                continue;
            }
            if seekers.iter().any(|sp| sp.distance(p.pos) <= CAPTURE_RADIUS) {
                p.caught = true;
                captured = Some(p.id);
                break;
            }
        }

        let remaining = self.players.iter().filter(|p| !p.is_seeker && !p.caught).count();
        if remaining == 0 && self.players.len() > 1 {
            self.phase = HideSeekPhase::Finished;
            self.winner = "Seekers".into();
        } else if self.time_left <= 0.0 {
            self.phase = HideSeekPhase::Finished;
            self.winner = format!("Hiders ({remaining} hidden)");
        }
        (pulsed, captured)
    }

    pub fn snapshot(&self) -> ModeSnapshot {
        let remaining = self.players.iter().filter(|p| !p.is_seeker && !p.caught).count();
        ModeSnapshot {
            kind: SnapKind::HideSeek,
            phase: match self.phase {
                HideSeekPhase::Hide => SnapPhase::Hide,
                HideSeekPhase::Seek => SnapPhase::Active,
                HideSeekPhase::Finished => SnapPhase::Finished,
            },
            time_left_ms: (self.time_left * 1000.0).round() as u32,
            it_ids: self.players.iter().filter(|p| p.is_seeker).map(|p| p.id).collect(),
            caught_ids: self.players.iter().filter(|p| p.caught).map(|p| p.id).collect(),
            pulse_tier: self.pulse_tier,
            pulse_dist_m: self.pulse_dist_m.round().clamp(0.0, 999.0) as u16,
            pulse_seq: self.pulse_seq,
            score_line: format!("{remaining} hiders left"),
            elo_delta: 0,
            winner: self.winner.clone(),
        }
    }
}

// --- AI Parkour Bot for Solo Tag & Hide & Seek -----------------------------------------------

#[derive(Clone, Debug)]
pub struct ModeBot {
    pub id: u16,
    pub name: String,
    pub sim: PlayerSim,
    pub hide_spot: Vec3,
    pub stuck_t: f32,
    pub wander_angle: f32,
}

impl ModeBot {
    pub fn new(id: u16, name: impl Into<String>, start: Vec3, hide_spot: Vec3, mode: GameMode) -> Self {
        let mut sim = PlayerSim::new(start, 0.0);
        sim.mode = mode;
        Self { id, name: name.into(), sim, hide_spot, stuck_t: 0.0, wander_angle: id as f32 * 2.1 }
    }

    /// Step the bot with real physics: chases `target` when hunting, evades when fleeing,
    /// or sprints to `hide_spot` during Hide & Seek hide phase.
    #[allow(clippy::too_many_arguments)]
    pub fn step_bot(
        &mut self,
        target: Vec3,
        flee: bool,
        hold_hide: bool,
        arena_center: Vec3,
        world: &impl CollisionWorld,
        features: &Features,
        tune: &Tuning,
        dt: f32,
    ) {
        let goal = if hold_hide {
            self.hide_spot
        } else if flee {
            let away = Vec3::new(self.sim.pos.x - target.x, 0.0, self.sim.pos.z - target.z).normalize_or(Vec3::X);
            let mut desired = self.sim.pos + away * 22.0;
            let from_center = Vec2::new(desired.x - arena_center.x, desired.z - arena_center.z);
            if from_center.length() > ARENA_RADIUS * 0.85 {
                let back = -from_center.normalize_or_zero();
                desired = self.sim.pos + Vec3::new(back.x, 0.0, back.y) * 20.0;
            }
            desired
        } else {
            target
        };

        let to = Vec3::new(goal.x - self.sim.pos.x, 0.0, goal.z - self.sim.pos.z);
        let dist = to.length();
        let mut yaw = if dist > 0.6 { yaw_of(to) } else { self.sim.yaw };
        let wish = if hold_hide && dist < 2.2 { Vec2::ZERO } else { Vec2::Y };

        let blocked = world
            .cast_ray(self.sim.pos + Vec3::Y * 0.85, Vec3::new(yaw.sin(), 0.0, -yaw.cos()), 1.5)
            .is_some();
        if blocked && dist > 1.5 {
            self.stuck_t += dt;
            if self.stuck_t > 0.45 {
                self.wander_angle += 1.35;
                self.stuck_t = 0.0;
            }
            yaw += if self.wander_angle.sin() >= 0.0 { 0.85 } else { -0.85 };
        } else {
            self.stuck_t = (self.stuck_t - dt).max(0.0);
        }

        let input = MoveInput {
            wish,
            yaw,
            jump: blocked && self.sim.grounded,
            ..Default::default()
        };
        self.sim.step(&input, world, features, tune, dt);
    }
}

// --- Network Wire Types ----------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModeAsk {
    StartTag(TagVariant),
    StartHideSeek,
    StartRankedTag,
    Leave,
    SetRank(u8),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SnapKind {
    #[default]
    None,
    TagClassic,
    TagInfection,
    HideSeek,
    RankedTag,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SnapPhase {
    #[default]
    Hide,
    Active,
    Finished,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModeSnapshot {
    pub kind: SnapKind,
    pub phase: SnapPhase,
    pub time_left_ms: u32,
    pub it_ids: Vec<u16>,
    pub caught_ids: Vec<u16>,
    pub pulse_tier: PulseTier,
    pub pulse_dist_m: u16,
    pub pulse_seq: u32,
    pub score_line: String,
    pub elo_delta: i32,
    pub winner: String,
}
