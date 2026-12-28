//! The tutorials while somebody takes one.

use crate::city_view::CityRes;
use crate::contest::{Contest, Now, Verdict, reward};
use crate::player::Player;
use crate::profile::Profile;
use crate::session::Session;
use crate::trials::{Cue, Trials};
use bevy::prelude::*;
use shared::city::City;
use shared::lessons::{Learned, Lesson, Pupil};
use shared::pace::Medal;
use shared::progress::lesson_key;

/// XP for a lesson, once.
const XP: u32 = 60;

#[derive(Resource, Default)]
pub struct School {
    pub at: Option<(usize, usize)>,
    pub pupil: Pupil,
    /// Seconds since the technique came off, for a word of praise.
    pub praised: f32,
}

impl School {
    pub fn begin(&mut self, stage: usize, lesson: usize, city: &City, player: &mut Player) {
        *self = Self { at: Some((stage, lesson)), praised: 99.0, ..default() };
        let Some(l) = self.lesson(city) else { return };
        player.teleport(l.start + Vec3::Y * 0.05, l.yaw);
        self.settle(l, player);
    }

    pub fn stop(&mut self) {
        *self = Self::default();
    }

    pub fn lesson<'a>(&self, city: &'a City) -> Option<&'a Lesson> {
        let (s, l) = self.at?;
        city.stages.get(s)?.lessons.get(l)
    }

    /// What a lesson lends, and where a fall leads back to.
    fn settle(&self, l: &Lesson, player: &mut Player) {
        player.lent = Some(l.kit);
        player.sim.lock_safe = true;
        player.sim.safe_pos = l.start + Vec3::Y * 0.05;
        player.sim.safe_yaw = l.yaw;
    }
}

pub fn tick(
    mut school: ResMut<School>,
    mut contest: ResMut<Contest>,
    mut trials: ResMut<Trials>,
    mut player: ResMut<Player>,
    mut profile: ResMut<Profile>,
    mut session: ResMut<Session>,
    city: Res<CityRes>,
    mut last: Local<Option<Vec3>>,
) {
    let now = player.sim.pos;
    let was = last.replace(now).unwrap_or(now);
    school.praised += shared::SIM_DT;
    let (Now::Lesson(..), Some((s, i))) = (contest.now, school.at) else { return };
    let Some(l) = school.lesson(&city.city) else { return };
    school.settle(l, &mut player);
    let events = &player.events[player.fresh.min(player.events.len())..];
    // A long way off is not where one learns this.
    let was = if was.distance(now) > 5.0 { now } else { was };
    let done = school.pupil.update(l, was, now, events);
    match done {
        Some(Learned::Technique) => {
            school.praised = 0.0;
            trials.cues.push(Cue::Split(Some(-1.0)));
        }
        Some(Learned::Lesson) => {
            let stage = &city.city.stages[s];
            let new = profile.data.medal(&lesson_key(stage.name, l.title)).is_none();
            let xp = reward(&mut profile, &mut session, lesson_key(stage.name, l.title), Some(Medal::Gold), XP, 0, "lesson");
            if i + 1 < stage.lessons.len() {
                trials.cues.push(Cue::Split(None));
                school.at = Some((s, i + 1));
                contest.now = Now::Lesson(s, i + 1);
                let next = &stage.lessons[i + 1];
                school.settle(next, &mut player);
            } else {
                trials.cues.push(Cue::Finish { best: true });
                contest.say(Verdict { title: stage.name.into(), big: "STAGE COMPLETE".into(), small: stage.blurb.into(), medal: Some(Medal::Gold), good: true, xp: if new { xp } else { 0 }, age: 0.0 });
                school.stop();
                contest.now = Now::Free;
                player.lent = None;
                player.sim.lock_safe = false;
            }
        }
        None => {}
    }
}
