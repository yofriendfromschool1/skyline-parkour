//! XP, unlocks and the current loadout, kept in `config/profile.toml`.

use crate::args::Args;
use crate::player::Player;
use crate::session::{NOTICE, Session};
use crate::settings::home;
use bevy::prelude::*;
use shared::movement::{MoveEvent, Tuning};
use shared::progress::{Progress, Unlock, combo_xp};
use std::path::PathBuf;

#[derive(Resource, Default)]
pub struct Profile {
    pub data: Progress,
    /// Unsaved changes, and how long they have waited.
    dirty: bool,
    wait: f32,
    /// XP just gained, for the HUD: amount, reason, age.
    pub gains: Vec<(u32, String, f32)>,
}

impl Profile {
    fn file() -> PathBuf {
        home().join("config").join("profile.toml")
    }

    pub fn load() -> Self {
        let file = Self::file();
        let mut data = match std::fs::read_to_string(&file) {
            Ok(t) => toml::from_str::<Progress>(&t).unwrap_or_else(|e| {
                // Hours of progress: keep the damaged file for rescue.
                let aside = file.with_extension("broken.toml");
                let _ = std::fs::rename(&file, &aside);
                eprintln!("profile.toml could not be read ({e}); kept as {}", aside.display());
                Progress::default()
            }),
            Err(_) => Progress::default(),
        };
        data.repair();
        Self { data, ..default() }
    }

    pub fn touch(&mut self) {
        self.dirty = true;
    }

    pub fn write(&self) {
        if let Err(e) = self.write_to(&Self::file()) {
            warn!("profile not saved: {e}");
        }
    }

    /// Serialize and atomically write profile TOML to `file` without ever panicking.
    pub fn write_to(&self, file: &std::path::Path) -> Result<(), String> {
        let text = toml::to_string_pretty(&self.data).map_err(|e| format!("serialize failed: {e}"))?;
        let parent = file.parent().ok_or_else(|| "profile path has no parent directory".to_string())?;
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        let part = file.with_extension("part");
        std::fs::write(&part, text).map_err(|e| e.to_string())?;
        std::fs::rename(&part, file).map_err(|e| e.to_string())
    }

    /// Credit XP and announce what it unlocked.
    pub fn earn(&mut self, xp: u32, why: &str, session: &mut Session) {
        if xp == 0 {
            return;
        }
        let news = self.data.earn(xp);
        self.credit(xp, why, news, session);
    }

    pub fn credit(&mut self, xp: u32, why: &str, news: Vec<Unlock>, session: &mut Session) {
        self.gains.push((xp, why.to_string(), 0.0));
        for n in news {
            session.say(n.0, NOTICE);
        }
        self.touch();
    }
}

/// Turn finished combos into XP.
pub fn bank(mut profile: ResMut<Profile>, player: Res<Player>, mut session: ResMut<Session>) {
    if player.events.is_empty() {
        return;
    }
    // Watching the built-in runner, or bending the physics, earns nothing.
    let fair = player.bot.is_none() && player.tune == Tuning::default();
    if fair {
        for e in &player.events {
            if let MoveEvent::Banked { score, chain } = e {
                let xp = combo_xp(*score, *chain);
                if xp > 0 {
                    profile.data.best_combo = profile.data.best_combo.max(*chain);
                    profile.earn(xp, &format!("{chain}-move combo"), &mut session);
                }
            }
        }
    }
}

/// Save a moment after the last change, so a burst of XP is one write.
pub fn autosave(mut profile: ResMut<Profile>, args: Res<Args>, time: Res<Time>, mut exit: MessageReader<AppExit>) {
    let dt = time.delta_secs();
    for g in &mut profile.gains {
        g.2 += dt;
    }
    if profile.gains.first().is_some_and(|g| g.2 > 4.0) {
        profile.gains.remove(0);
    }
    let leaving = exit.read().next().is_some();
    if !profile.dirty {
        return;
    }
    profile.wait += dt;
    if profile.wait > 1.5 || leaving {
        profile.wait = 0.0;
        profile.dirty = false;
        if !args.automated() && !cfg!(test) {
            profile.write();
        }
    }
}

#[cfg(test)]
mod tests {
    use shared::city::Rarity;
    use shared::loadout::*;
    use shared::progress::Progress;

    #[test]
    fn progress_survives_the_file() {
        let mut p = Progress { sandbox: true, best_combo: 41, ..Default::default() };
        p.earn(12_345);
        p.collect(2026, 3, Rarity::Epic);
        p.loadout = Loadout { glove: Glove::Twin, left: LeftGear::MagRail, back: BackGear::Overdrive, leg: LegGear::Thrusters, hip: HipGear::CyberLeg, glove_skin: 4, left_skin: 8, accent: 7, glowing: true, cycle: 2 };
        let text = toml::to_string_pretty(&p).unwrap();
        assert_eq!(toml::from_str::<Progress>(&text).unwrap(), p, "{text}");
        assert_eq!(toml::from_str::<Progress>("").unwrap(), Progress::default());
    }

    /// Files from when boots shared the back slot, and with gear nobody knows.
    #[test]
    fn older_loadouts_move_over() {
        let read = |back: &str| toml::from_str::<Progress>(&format!("xp = 1985\nsandbox = true\nbags = []\n[loadout]\nglove = \"Vanguard\"\nleft = \"Clamp\"\nback = \"{back}\"\nglove_skin = 0\nleft_skin = 0\n")).unwrap();
        let p = read("Overdrive");
        assert_eq!((p.xp, p.loadout.glove, p.loadout.left, p.loadout.back, p.loadout.leg), (1985, Glove::Radiant, LeftGear::Clamp, BackGear::Overdrive, LegGear::None));
        assert_eq!((read("ShockBoots").loadout.back, read("ShockBoots").loadout.leg), (BackGear::None, LegGear::Impact));
        let odd = read("Trampoline");
        assert_eq!((odd.xp, odd.loadout.left, odd.loadout.back), (1985, LeftGear::Clamp, BackGear::None));
    }

    /// Regression test for the delayed `UnsupportedNone` TOML flush panic when only some
    /// of the 5 saved-position slots are populated.
    #[test]
    fn partial_saved_positions_flush_and_reload_without_panic() {
        use shared::glam::Vec3;
        use shared::GameMode;
        use shared::movement::PlayerSim;
        use shared::progress::saved_key;
        use shared::saved_pos::SavedSlots;

        let mut profile = super::Profile::default();
        let key = saved_key(GameMode::Reborn, 2026);
        let mut sim = PlayerSim::new(Vec3::new(12.5, 34.0, -56.25), 1.25);
        sim.grounded = true;
        sim.grounded_time = 0.65;
        sim.pitch = -0.18;

        // Save into Slot 1 ONLY (Slots 2..=5 empty -> previously panicked with UnsupportedNone!).
        let saved1 = profile.data.saved_positions.entry(key.clone()).or_default().save(0, &sim).unwrap();
        profile.touch();

        let dir = std::env::temp_dir().join("skyline_v10_profile_flush_test");
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("profile.toml");
        profile.write_to(&path).expect("partial saved slots must serialize cleanly to TOML");

        let reloaded: Progress = toml::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(reloaded.saved_positions[&key].get(0), Some(saved1));
        for empty in 1..5 {
            assert_eq!(reloaded.saved_positions[&key].get(empty), None);
        }

        // Load Slot 1, move, overwrite Slot 3, flush again, and verify exact round-trip!
        let mut runner = PlayerSim::new(Vec3::ZERO, 0.0);
        reloaded.saved_positions[&key].load(0, &mut runner).unwrap();
        assert!((runner.pos - saved1.pos).length() < 1e-4);
        assert!((runner.pitch + 0.18).abs() < 1e-4);

        let mut profile2 = super::Profile { data: reloaded, ..Default::default() };
        runner.pos = Vec3::new(-99.0, 120.5, 42.0);
        runner.grounded = true;
        runner.grounded_time = 0.55;
        let saved3 = profile2.data.saved_positions.entry(key.clone()).or_default().save(2, &runner).unwrap();
        profile2.write_to(&path).expect("overwrite slot 3 must flush cleanly");

        let reloaded2: Progress = toml::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(reloaded2.saved_positions[&key].get(0), Some(saved1));
        assert_eq!(reloaded2.saved_positions[&key].get(2), Some(saved3));
        assert_eq!(reloaded2.saved_positions[&key].active, 2);
        assert_eq!(reloaded2.saved_positions[&key].filled_count(), 2);

        // Legacy TOML array compatibility.
        let legacy = "active = 1\n[[slots]]\npos = [1.0, 2.0, 3.0]\nyaw = 0.5\npitch = -0.1\n";
        let parsed: SavedSlots = toml::from_str(legacy).unwrap();
        assert_eq!(parsed.get(0).unwrap().pos, Vec3::new(1.0, 2.0, 3.0));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
