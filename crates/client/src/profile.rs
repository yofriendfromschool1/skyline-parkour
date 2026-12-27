//! XP, unlocks and the current loadout, kept in `config/profile.toml`.

use crate::args::Args;
use crate::city_view::CityRes;
use crate::player::Player;
use crate::session::{NOTICE, Session};
use crate::settings::home;
use crate::trials::Trials;
use bevy::prelude::*;
use shared::movement::{MoveEvent, Tuning};
use shared::progress::{Progress, Unlock, combo_xp, trial_xp};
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
        let file = Self::file();
        let text = toml::to_string_pretty(&self.data).expect("progress is plain data");
        let result = std::fs::create_dir_all(file.parent().expect("file has a folder")).and_then(|()| {
            let part = file.with_extension("part");
            std::fs::write(&part, text)?;
            std::fs::rename(&part, &file)
        });
        if let Err(e) = result {
            warn!("profile not saved: {e}");
        }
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

/// Turn finished combos and trials into XP.
pub fn bank(mut profile: ResMut<Profile>, player: Res<Player>, mut trials: ResMut<Trials>, mut session: ResMut<Session>, city: Res<CityRes>) {
    let finished = std::mem::take(&mut trials.finished);
    if player.events.is_empty() && finished.is_empty() {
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
    for (course, best) in finished {
        let gates = city.city.courses[course].gates.len();
        profile.earn(trial_xp(gates, best), if best { "personal best" } else { "time trial" }, &mut session);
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
}
