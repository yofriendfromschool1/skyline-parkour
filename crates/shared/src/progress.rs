//! XP, levels and what they unlock. Pure data; the client saves it.

use crate::city::Rarity;
use crate::loadout::{BackGear, Glove, LeftGear, LegGear, Loadout, SKINS};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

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

/// Skill runs without left-arm gear are worth more.
pub const GEARLESS_BONUS: f32 = 1.2;

/// XP for a finished combo. Short scraps are worth nothing, long ones more than
/// their sum.
pub fn combo_xp(score: f32, chain: u32, gearless: bool) -> u32 {
    if chain < 3 {
        return 0;
    }
    let long = 1.0 + (chain.min(60) as f32 - 3.0) * 0.015;
    (score * 0.12 * long * if gearless { GEARLESS_BONUS } else { 1.0 }).round() as u32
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
    pub loadout: Loadout,
}

/// Something newly available, for the notification.
#[derive(Clone, Debug, PartialEq)]
pub struct Unlock(pub String);

impl Progress {
    pub fn level(&self) -> u32 {
        level_of(self.xp).0
    }

    pub fn has_glove(&self, g: Glove) -> bool {
        self.sandbox || self.level() >= g.level()
    }
    pub fn has_left(&self, g: LeftGear) -> bool {
        self.sandbox || self.level() >= g.level()
    }
    pub fn has_back(&self, g: BackGear) -> bool {
        self.sandbox || self.level() >= g.level()
    }
    pub fn has_leg(&self, g: LegGear) -> bool {
        self.sandbox || self.level() >= g.level()
    }

    fn found(&self, r: Rarity) -> u32 {
        match r {
            Rarity::Common => self.common,
            Rarity::Rare => self.rare,
            Rarity::Epic => self.epic,
        }
    }

    pub fn has_skin(&self, i: usize) -> bool {
        self.sandbox || SKINS.get(i).is_some_and(|s| s.needs.is_none_or(|(r, n)| self.found(r) >= n))
    }

    /// Take off anything that is not (or no longer) unlocked.
    pub fn repair(&mut self) {
        let mut l = self.loadout;
        if !self.has_glove(l.glove) {
            l.glove = Glove::default();
        }
        if !self.has_left(l.left) {
            l.left = LeftGear::default();
        }
        if !self.has_back(l.back) {
            l.back = BackGear::default();
        }
        if !self.has_leg(l.leg) {
            l.leg = LegGear::default();
        }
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
            out.extend(Glove::ALL.iter().filter(|g| g.level() == l).map(|g| Unlock(format!("Unlocked: {}", g.name()))));
            out.extend(LeftGear::ALL.iter().filter(|g| g.level() == l).map(|g| Unlock(format!("Unlocked: {}", g.name()))));
            out.extend(BackGear::ALL.iter().filter(|g| g.level() == l).map(|g| Unlock(format!("Unlocked: {}", g.name()))));
            out.extend(LegGear::ALL.iter().filter(|g| g.level() == l).map(|g| Unlock(format!("Unlocked: {}", g.name()))));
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
        let had: Vec<bool> = SKINS.iter().map(|s| s.needs.is_none_or(|(r, n)| self.found(r) >= n)).collect();
        match rarity {
            Rarity::Common => self.common += 1,
            Rarity::Rare => self.rare += 1,
            Rarity::Epic => self.epic += 1,
        }
        let mut out = self.earn(bag_xp(rarity));
        for (s, had) in SKINS.iter().zip(had) {
            if !had && s.needs.is_none_or(|(r, n)| self.found(r) >= n) {
                out.push(Unlock(format!("New colourway: {}", s.name)));
            }
        }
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
    fn combos_pay_for_length_and_for_going_gearless() {
        assert_eq!(combo_xp(500.0, 2, true), 0);
        let (short, long) = (combo_xp(300.0, 5, false), combo_xp(300.0, 25, false));
        assert!(long > short);
        let bare = combo_xp(1000.0, 10, true) as f32 / combo_xp(1000.0, 10, false) as f32;
        assert!((bare - 1.2).abs() < 0.02, "{bare}");
        assert!(trial_xp(6, true) == 2 * trial_xp(6, false));
    }

    #[test]
    fn earning_unlocks_in_order_and_reports_it() {
        let mut p = Progress::default();
        assert!(!p.has_left(LeftGear::MagRail) && p.has_glove(Glove::Wraps));
        let need: u32 = (1..5).map(step).sum();
        let news = p.earn(need);
        assert_eq!(p.level(), 5);
        assert!(news.contains(&Unlock("Unlocked: Mag Rail".into())) && news.contains(&Unlock("Unlocked: Carbon Grips".into())), "{news:?}");
        assert!(p.has_left(LeftGear::MagRail) && !p.has_glove(Glove::Vanguard));
    }

    #[test]
    fn sandbox_opens_everything_without_touching_progress() {
        let mut p = Progress { sandbox: true, ..Default::default() };
        p.loadout = Loadout { glove: Glove::Vanguard, left: LeftGear::Clamp, back: BackGear::Glider, leg: LegGear::Phase, glove_skin: 9, left_skin: 9 };
        p.repair();
        assert_eq!(p.loadout.glove, Glove::Vanguard);
        p.sandbox = false;
        p.repair();
        assert_eq!(p.loadout, Loadout::default());
        assert_eq!((p.xp, p.level()), (0, 1));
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
