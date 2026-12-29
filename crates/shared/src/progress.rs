//! XP, levels and what they unlock. Pure data; the client saves it.

use crate::city::Rarity;
use crate::loadout::{BackGear, Glove, HipGear, Item, LeftGear, LegGear, Loadout, Need, SKINS};
use crate::pace::Medal;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const MAX_LEVEL: u32 = 60;

/// XP needed to go from `level` to the next one.
pub fn step(level: u32) -> u32 {
    200 + 90 * (level - 1) + 6 * (level - 1) * (level - 1)
}

/// Level for a total, and progress through it from 0 to 1.
pub fn level_of(xp: u64) -> (u32, f32) {
    let mut left = xp;
    for l in 1..MAX_LEVEL {
        let need = step(l) as u64;
        if left < need {
            return (l, left as f32 / need as f32);
        }
        left -= need;
    }
    (MAX_LEVEL, 1.0)
}

/// XP for a finished combo. Short scraps are worth nothing, long ones more than
/// their sum. What the gear costs is already in the score, by way of its flow.
pub fn combo_xp(score: f32, chain: u32) -> u32 {
    if chain < 3 {
        return 0;
    }
    let long = 1.0 + (chain.min(60) as f32 - 3.0) * 0.015;
    (score * 0.11 * long).round() as u32
}

/// XP for a medal won for the first time.
pub fn medal_xp(level: crate::city::Level, medal: Medal) -> u32 {
    [60, 100, 150, 220][level as usize] * (medal as u32 + 1)
}

/// XP for finishing a course of `gates` rings; a personal best doubles it.
pub fn trial_xp(gates: usize, best: bool) -> u32 {
    let base = 60 + 25 * gates as u32;
    if best { base * 2 } else { base }
}

pub fn bag_xp(r: Rarity) -> u32 {
    match r {
        Rarity::Common => 60,
        Rarity::Rare => 180,
        Rarity::Epic => 500,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Progress {
    pub xp: u64,
    /// Everything selectable, for trying things out. Earned progress is kept apart.
    pub sandbox: bool,
    pub best_combo: u32,
    /// Bags found, as `seed-index`, so another city has its own set.
    pub bags: BTreeSet<String>,
    /// How many of each rarity, over all cities.
    pub common: u32,
    pub rare: u32,
    pub epic: u32,
    /// Medals by what they are for, bronze 1 to master 4; see the `*_key` functions.
    pub medals: BTreeMap<String, u8>,
    pub loadout: Loadout,
    /// Pure Reborn-only kit & runner style (completely isolated from Legacy gear).
    pub reborn_loadout: crate::loadout::RebornLoadout,
    /// Five-slot saved positions persisted per `(GameMode, seed)`.
    pub saved_positions: BTreeMap<String, crate::saved_pos::SavedSlots>,
    /// Persistent competitive Ranked ELO & win stats (Legacy & Reborn kept separate).
    pub ranked: crate::modes::RankedProfile,
    /// Persistent Floor Is Lava wins & fastest summit times (Legacy & Reborn kept separate).
    #[serde(default)]
    pub lava: crate::modes::LavaProfile,
}

/// Key under which saved positions are persisted for a given mode and city seed.
pub fn saved_key(mode: crate::GameMode, seed: u64) -> String {
    format!("{:?}/{seed}", mode)
}

/// What a medal is for. Every city and every division has its own.
pub fn trial_key(seed: u64, course: &str, geared: bool) -> String {
    format!("trial/{seed}/{course}/{}", if geared { "geared" } else { "gearless" })
}

pub fn race_key(seed: u64, race: &str) -> String {
    format!("race/{seed}/{race}")
}

pub fn mission_key(seed: u64, mission: &str) -> String {
    format!("mission/{seed}/{mission}")
}

pub fn lesson_key(stage: &str, lesson: &str) -> String {
    format!("lesson/{stage}/{lesson}")
}

/// Lessons in the school.
pub const LESSONS: usize = 18;

/// Something newly available, for the notification.
#[derive(Clone, Debug, PartialEq)]
pub struct Unlock(pub String);

impl Progress {
    pub fn level(&self) -> u32 {
        level_of(self.xp).0
    }

    /// Whether something can be worn: earned, or opened by the sandbox.
    pub fn has(&self, item: impl Item) -> bool {
        self.sandbox || self.level() >= item.level()
    }

    pub fn has_reborn_glove(&self, g: crate::loadout::RebornGlove) -> bool {
        self.sandbox || self.level() >= g.level()
    }

    pub fn has_reborn_primary(&self, p: crate::loadout::RebornPrimary) -> bool {
        self.sandbox || self.level() >= p.level()
    }

    pub fn has_reborn_tier(&self, tier: u8) -> bool {
        self.sandbox || self.level() >= crate::loadout::RebornPrimary::tier_level(tier)
    }

    pub fn has_reborn_cable(&self, c: crate::loadout::RebornCable) -> bool {
        self.sandbox || self.level() >= c.level()
    }

    pub fn has_reborn_utility(&self, u: crate::loadout::RebornGear) -> bool {
        self.sandbox || self.level() >= u.level()
    }

    pub fn repair_reborn(&mut self) {
        let lvl = self.level();
        let rl = &mut self.reborn_loadout;
        if !self.sandbox {
            if lvl < rl.glove.level() {
                rl.glove = crate::loadout::RebornGlove::Drifter;
            }
            if lvl < rl.primary.level() {
                rl.primary = crate::loadout::RebornPrimary::SwingGrappler;
            }
            let max_tier = [1u8, 2, 3].into_iter().rev().find(|t| lvl >= crate::loadout::RebornPrimary::tier_level(*t)).unwrap_or(1);
            rl.yank_tier = rl.yank_tier.clamp(1, max_tier);
            rl.swing_tier = rl.swing_tier.clamp(1, max_tier);
            if lvl < rl.cable.level() {
                rl.cable = crate::loadout::RebornCable::ZiplineHook;
            }
            if lvl < crate::loadout::RebornGear::AdrenalineSurge.level() {
                rl.surge = false;
            }
        }
    }

    /// The level gear that grows with the player goes by. The sandbox tries out the
    /// best of everything.
    pub fn gear_level(&self) -> u32 {
        if self.sandbox { MAX_LEVEL } else { self.level() }
    }

    fn found(&self, r: Rarity) -> u32 {
        match r {
            Rarity::Common => self.common,
            Rarity::Rare => self.rare,
            Rarity::Epic => self.epic,
        }
    }

    pub fn has_skin(&self, i: usize) -> bool {
        self.sandbox || self.earned_skin(i)
    }

    fn earned_skin(&self, i: usize) -> bool {
        let count = |what: &str, least: u8| self.medals.iter().filter(|(k, v)| k.starts_with(what) && **v >= least).count() as u32;
        SKINS.get(i).is_some_and(|s| match s.needs {
            None => true,
            Some(Need::Bags(r, n)) => self.found(r) >= n,
            Some(Need::Golds(n)) => count("trial/", 3) + count("race/", 3) >= n,
            Some(Need::Missions(n)) => count("mission/", 1) >= n,
            Some(Need::School) => count("lesson/", 1) as usize >= LESSONS,
        })
    }

    /// Colourways earned so far, to tell afterwards which are new.
    fn skins(&self) -> Vec<bool> {
        (0..SKINS.len()).map(|i| self.earned_skin(i)).collect()
    }

    pub fn medal(&self, key: &str) -> Option<Medal> {
        self.medals.get(key).and_then(|m| Medal::ALL.get((*m as usize).checked_sub(1)?)).copied()
    }

    /// Hang up a medal. `None` if there is one as good already; else what that opens.
    pub fn award(&mut self, key: String, medal: Medal) -> Option<Vec<Unlock>> {
        let new = medal as u8 + 1;
        if self.medals.get(&key).is_some_and(|m| *m >= new) {
            return None;
        }
        let had = self.skins();
        self.medals.insert(key, new);
        Some(self.opened_since(&had))
    }

    fn opened_since(&self, had: &[bool]) -> Vec<Unlock> {
        SKINS.iter().zip(had).zip(self.skins()).filter(|((_, had), now)| !**had && *now).map(|((s, _), _)| Unlock(format!("New colourway: {}", s.name))).collect()
    }

    /// Take off anything that is not (or no longer) unlocked.
    pub fn repair(&mut self) {
        let mut l = self.loadout;
        fn keep<T: Item>(p: &Progress, worn: &mut T) {
            if !p.has(*worn) {
                *worn = T::default();
            }
        }
        keep(self, &mut l.glove);
        keep(self, &mut l.left);
        keep(self, &mut l.back);
        keep(self, &mut l.leg);
        keep(self, &mut l.hip);
        for s in [&mut l.glove_skin, &mut l.left_skin] {
            if !self.has_skin(*s as usize) {
                *s = 0;
            }
        }
        self.loadout = l;
    }

    /// Add XP and list what the new level brings.
    pub fn earn(&mut self, xp: u32) -> Vec<Unlock> {
        let before = self.level();
        self.xp += xp as u64;
        let now = self.level();
        let mut out = Vec::new();
        for l in before + 1..=now {
            out.push(Unlock(format!("Level {l}")));
            fn opened<T: Item>(level: u32, out: &mut Vec<Unlock>) {
                out.extend(T::ALL.iter().filter(|g| g.level() == level).map(|g| Unlock(format!("Unlocked: {}", g.name()))));
            }
            opened::<Glove>(l, &mut out);
            opened::<LeftGear>(l, &mut out);
            opened::<BackGear>(l, &mut out);
            opened::<LegGear>(l, &mut out);
            opened::<HipGear>(l, &mut out);
        }
        out
    }

    pub fn has_bag(&self, seed: u64, index: usize) -> bool {
        self.bags.contains(&format!("{seed}-{index}"))
    }

    /// Pick up a bag. `None` if it was already taken.
    pub fn collect(&mut self, seed: u64, index: usize, rarity: Rarity) -> Option<Vec<Unlock>> {
        if !self.bags.insert(format!("{seed}-{index}")) {
            return None;
        }
        let had = self.skins();
        match rarity {
            Rarity::Common => self.common += 1,
            Rarity::Rare => self.rare += 1,
            Rarity::Epic => self.epic += 1,
        }
        let mut out = self.earn(bag_xp(rarity));
        out.extend(self.opened_since(&had));
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_get_steadily_harder() {
        assert_eq!(level_of(0), (1, 0.0));
        assert_eq!(level_of(200).0, 2);
        assert_eq!(level_of(199).0, 1);
        assert!((1..MAX_LEVEL - 1).all(|l| step(l + 1) > step(l)));
        assert_eq!(level_of(u64::MAX / 2), (MAX_LEVEL, 1.0));
        let total: u64 = (1..20).map(|l| step(l) as u64).sum();
        println!("top gloves at {total} XP");
    }

    #[test]
    fn combos_pay_for_length() {
        assert_eq!(combo_xp(500.0, 2), 0);
        assert!(combo_xp(300.0, 25) > combo_xp(300.0, 5));
        assert!(trial_xp(6, true) == 2 * trial_xp(6, false));
    }

    #[test]
    fn earning_unlocks_in_order_and_reports_it() {
        let mut p = Progress::default();
        assert!(!p.has(LeftGear::MagRail) && p.has(Glove::Runner));
        let need: u32 = (1..5).map(step).sum();
        let news = p.earn(need);
        assert_eq!(p.level(), 5);
        assert!(news.contains(&Unlock("Unlocked: Mag Rail".into())) && news.contains(&Unlock("Unlocked: Obsidian Glove".into())), "{news:?}");
        assert!(p.has(LeftGear::MagRail) && !p.has(Glove::Radiant));
    }

    #[test]
    fn sandbox_opens_everything_without_touching_progress() {
        let mut p = Progress { sandbox: true, ..Default::default() };
        p.loadout = Loadout { glove: Glove::Radiant, left: LeftGear::Clamp, back: BackGear::Glider, leg: LegGear::Phase, hip: HipGear::Can, glove_skin: 9, left_skin: 9, ..Default::default() };
        p.repair();
        assert_eq!((p.loadout.glove, p.gear_level()), (Glove::Radiant, MAX_LEVEL));
        p.sandbox = false;
        p.repair();
        assert_eq!(p.loadout, Loadout::default());
        assert_eq!((p.xp, p.level(), p.gear_level()), (0, 1, 1));
    }

    #[test]
    fn medals_only_get_better_and_open_colourways_too() {
        let mut p = Progress::default();
        let skin = |name: &str| SKINS.iter().position(|s| s.name == name).unwrap();
        let k = trial_key(1, "A", false);
        assert_eq!(p.award(k.clone(), Medal::Silver), Some(vec![]));
        assert_eq!(p.award(k.clone(), Medal::Bronze), None);
        assert_eq!((p.award(k.clone(), Medal::Gold), p.medal(&k)), (Some(vec![]), Some(Medal::Gold)));
        // The same course with gear counts on its own.
        assert_eq!(p.medal(&trial_key(1, "A", true)), None);
        for c in ["B", "C", "D"] {
            p.award(trial_key(1, c, true), Medal::Master);
        }
        assert!(!p.has_skin(skin("Podium")));
        assert_eq!(p.award(race_key(1, "R"), Medal::Gold), Some(vec![Unlock("New colourway: Podium".into())]));
        assert!(p.has_skin(skin("Podium")));
        for m in 0..8 {
            p.award(mission_key(1, &m.to_string()), Medal::Bronze);
        }
        assert!(p.has_skin(skin("Courier Line")) && !p.has_skin(skin("Graduate")));
        // The school is as long as it says.
        let city = crate::city::City::generate(crate::DEFAULT_SEED);
        assert_eq!(city.stages.iter().map(|s| s.lessons.len()).sum::<usize>(), LESSONS);
        for s in &city.stages {
            for l in &s.lessons {
                p.award(lesson_key(s.name, l.title), Medal::Gold);
            }
        }
        assert!(p.has_skin(skin("Graduate")));
    }

    #[test]
    fn bags_count_once_and_open_colourways() {
        let mut p = Progress::default();
        assert!(!p.has_skin(2));
        for i in 0..3 {
            assert!(p.collect(7, i, Rarity::Common).is_some());
        }
        assert!(p.has_skin(2) && !p.has_skin(5));
        assert_eq!(p.collect(7, 0, Rarity::Common), None, "the same bag twice");
        assert!(p.collect(8, 0, Rarity::Rare).is_some(), "another city has its own bags");
        assert_eq!((p.common, p.rare, p.xp), (3, 1, 3 * 60 + 180));
    }
}
