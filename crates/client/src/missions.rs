//! Missions while they run.

use crate::city_view::CityRes;
use crate::contest::{Contest, Now, Verdict, reward};
use crate::player::Player;
use crate::profile::Profile;
use crate::session::Session;
use crate::trials::{Cue, Trials};
use bevy::prelude::*;
use shared::missions::{Attempt, Happened, Mission, Outcome, Task, mission_xp};
use shared::movement::Tuning;
use shared::pace::{self, Medal};
use shared::progress::mission_key;
use shared::protocol::format_ms;

#[derive(Resource, Default)]
pub struct Jobs {
    pub at: Option<usize>,
    pub go: Attempt,
    /// Seconds there are.
    pub limit: f32,
    par: u32,
    assisted: bool,
}

impl Jobs {
    pub fn begin(&mut self, m: usize, par: Option<u32>) {
        // A city whose runner could not do it gives ten minutes.
        let par = par.unwrap_or(300_000);
        *self = Self { at: Some(m), limit: pace::limit(par), par, ..default() };
    }

    pub fn stop(&mut self) {
        self.at = None;
        self.go = default();
    }

    /// Over, and nobody has asked for another go.
    pub fn idle(&self) -> bool {
        self.at.is_none()
    }

    /// Where to go now.
    pub fn goal(&self, m: &Mission) -> Option<Vec3> {
        let first = m.tasks.get(self.go.task)?;
        self.at?;
        if let Task::Reach(at, _) = first { Some(*at) } else { None }
    }

    pub fn left(&self) -> f32 {
        (self.limit - self.go.time).max(0.0)
    }
}

pub fn tick(
    mut jobs: ResMut<Jobs>,
    mut contest: ResMut<Contest>,
    mut trials: ResMut<Trials>,
    player: Res<Player>,
    mut profile: ResMut<Profile>,
    mut session: ResMut<Session>,
    city: Res<CityRes>,
    mut last: Local<Option<Vec3>>,
) {
    let was = last.replace(player.sim.pos).unwrap_or(player.sim.pos);
    let (Now::Mission(i), Some(_)) = (contest.now, jobs.at) else { return };
    let m = &city.city.missions[i];
    jobs.assisted |= player.bot.is_some() || player.tune != Tuning::default();
    let limit = jobs.limit;
    match jobs.go.update(m, limit, was, &player.sim, &player.events[player.fresh.min(player.events.len())..], shared::SIM_DT) {
        Some(Happened::Begun) => trials.cues.push(Cue::Start),
        Some(Happened::Task(_)) => trials.cues.push(Cue::Split(Some(-1.0))),
        Some(Happened::Over(o)) => {
            let medal = if let Outcome::Done(ms) = o { Some(Medal::of(ms, jobs.par).unwrap_or(Medal::Bronze)) } else { None };
            let fair = !jobs.assisted;
            let xp = match medal {
                Some(medal) if fair => {
                    let base = mission_xp(m.level, medal as u32 + 1);
                    reward(&mut profile, &mut session, mission_key(city.city.seed, m.name), Some(medal), base / 2, base, "mission")
                }
                _ => 0,
            };
            let (big, small) = match o {
                Outcome::Done(ms) => (format_ms(ms), if fair { format!("{} left on the clock", format_ms((jobs.left() * 1000.0) as u32)) } else { "Practice: the runner or changed tuning helped".into() }),
                _ => (o.text().to_string(), "Once more?".into()),
            };
            trials.cues.push(Cue::Finish { best: medal.is_some() });
            contest.say(Verdict { title: m.name.into(), big, small, medal, good: medal.is_some(), xp, age: 0.0 });
            jobs.at = None;
        }
        None => {}
    }
}
