//! Races: a lobby at the start line, three, two, one, and places that change with every
//! ring. Alone, three runners of the house keep one company.

use crate::city_view::CityRes;
use crate::contest::{Contest, Now, Verdict, reward};
use crate::player::Player;
use crate::profile::Profile;
use crate::room::Room;
use crate::session::{NOTICE, Session};
use crate::trials::{Cue, Trials};
use bevy::prelude::*;
use shared::city::City;
use shared::loadout::Loadout;
use shared::movement::{Tuning, yaw_of};
use shared::pace::{Medal, at_pace};
use shared::progress::{medal_xp, race_key, trial_xp};
use shared::protocol::{Phase, RaceAsk, RaceState, format_ms};
use shared::trials::{Record, passed};
use std::sync::Arc;

/// Who runs along when nobody else does, and how fast.
const HOUSE: [(&str, Medal); 3] = [("Juno", Medal::Gold), ("Tamsin", Medal::Silver), ("Okoro", Medal::Master)];

#[derive(Resource, Default)]
pub struct Racing {
    /// The race somebody has a place in.
    pub mine: Option<usize>,
    /// Ring that is next, as seen here: the server says the same a moment later.
    next: usize,
    /// Seconds since GO, while running.
    since: Option<f32>,
    pub splits: Vec<(f32, Option<f32>)>,
    pub delta: Option<(f32, f32)>,
    finished: Option<f32>,
    pub rivals: Vec<(String, Arc<Record>)>,
    /// The last number of the countdown that was heard.
    counted: i32,
    placed: bool,
    said: bool,
    assisted: bool,
    /// Asked for, and not heard back yet.
    waiting: f32,
}

/// One line of the standings.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub name: String,
    pub detail: String,
    pub me: bool,
    pub done: bool,
}

impl Racing {
    pub fn state<'a>(&self, session: &'a Session) -> Option<&'a RaceState> {
        session.races.get(&(self.mine? as u8))
    }

    /// How many there are, the house not counted.
    pub fn crowd(&self, session: &Session) -> usize {
        self.state(session).map_or(0, |s| s.racers.len())
    }

    pub fn next_gate(&self) -> usize {
        self.next
    }

    /// Seconds since GO, until the end of the race.
    pub fn time(&self) -> Option<f32> {
        self.since
    }

    /// One's own clock: it stands at the finish.
    pub fn clock(&self) -> Option<f32> {
        self.finished.or(self.since)
    }

    pub fn finished(&self) -> bool {
        self.finished.is_some()
    }

    fn reset(&mut self) {
        let (mine, waiting) = (self.mine, self.waiting);
        *self = Self { mine, waiting, next: 0, ..default() };
    }

    pub fn join(&mut self, r: usize, city: &City, session: &mut Session, player: &mut Player) {
        self.mine = Some(r);
        self.waiting = 2.5;
        self.reset();
        let course = &city.races[r];
        player.teleport(course.grid(1) + Vec3::Y * 0.05, course.start_yaw);
        if let Some(net) = &mut session.net {
            net.race(RaceAsk::Join(r as u8));
        }
    }

    pub fn leave(&mut self, session: &mut Session) {
        if self.mine.take().is_some()
            && let Some(net) = &mut session.net
        {
            net.race(RaceAsk::Leave);
        }
        self.waiting = 0.0;
        self.reset();
    }

    /// The key says ready, or not after all. `false` if there is nothing to be ready for.
    pub fn ready_key(&mut self, session: &mut Session) -> bool {
        let id = session.net.as_ref().map(|n| n.id);
        let Some(state) = self.state(session) else { return false };
        if !matches!(state.phase, Phase::Open | Phase::Set { .. }) {
            return false;
        }
        let ready = state.racers.iter().find(|r| Some(r.id) == id).is_some_and(|r| r.ready);
        if let Some(net) = &mut session.net {
            net.race(RaceAsk::Ready(!ready));
        }
        true
    }

    /// Everybody in order: those who are through, then by rings, then by who is nearer to
    /// the next one.
    pub fn standings(&self, city: &City, session: &Session, player: &Player) -> Vec<Row> {
        let (Some(k), Some(state)) = (self.mine, self.state(session)) else { return vec![] };
        let gates = &city.races[k].gates;
        let id = session.net.as_ref().map(|n| n.id);
        let mut all: Vec<((u32, u32, u32), Row)> = Vec::new();
        let key = |done: Option<u32>, next: usize, at: Option<Vec3>, out: bool| match done {
            Some(ms) => (0, ms, 0),
            None => {
                let far = at.zip(gates.get(next)).map_or(9_999.0, |(a, g)| a.distance(*g));
                (if out { 2 } else { 1 }, 1000 - next as u32, (far * 10.0) as u32)
            }
        };
        let running = self.since.is_some();
        let detail = |done: Option<u32>, next: usize, out: bool, ready: bool| {
            if let Some(ms) = done {
                format_ms(ms)
            } else if out {
                "out".into()
            } else if running {
                format!("{}/{}", next.saturating_sub(1), gates.len() - 1)
            } else if ready {
                "ready".into()
            } else {
                "...".into()
            }
        };
        for r in &state.racers {
            let me = Some(r.id) == id;
            let name = if me { "You".to_string() } else { session.name_of(r.id) };
            let (next, at) = if me { (self.next.max(r.next as usize), Some(player.sim.pos)) } else { (r.next as usize, session.remotes.get(&r.id).and_then(|p| p.shown.map(|s| s.pos))) };
            let done = if me { self.finished.map(|t| (t * 1000.0) as u32) } else { r.done.then_some(r.ms) };
            all.push((key(done, next, at, r.out), Row { name, detail: detail(done, next, r.out && done.is_none(), r.ready), me, done: done.is_some() }));
        }
        for (name, r) in &self.rivals {
            let t = self.since.unwrap_or(0.0);
            let next = 1 + r.splits.iter().filter(|s| **s <= t).count();
            let done = (t * 1000.0 >= r.ms as f32).then_some(r.ms);
            all.push((key(done, next, r.ghost_at(t).map(|g| g.0.pos), false), Row { name: name.clone(), detail: detail(done, next, false, true), me: false, done: done.is_some() }));
        }
        all.sort_by_key(|a| a.0);
        all.into_iter().map(|a| a.1).collect()
    }
}

/// Seconds until GO, if everybody is ready.
pub fn countdown(state: &RaceState, clock: f64) -> Option<f32> {
    if let Phase::Set { go } = state.phase { Some((go as f64 / 1000.0 - clock) as f32).filter(|s| *s > 0.0) } else { None }
}

#[allow(clippy::too_many_arguments)]
pub fn tick(
    mut racing: ResMut<Racing>,
    mut contest: ResMut<Contest>,
    mut trials: ResMut<Trials>,
    mut player: ResMut<Player>,
    mut profile: ResMut<Profile>,
    mut session: ResMut<Session>,
    (city, room): (Res<CityRes>, Res<Room>),
    mut last: Local<Option<(u8, Vec3)>>,
) {
    let pos = player.sim.pos;
    let was = match last.replace((player.warp, pos)) {
        Some((w, p)) if w == player.warp => p,
        _ => pos,
    };
    let (Now::Race(k), Some(_)) = (contest.now, racing.mine) else { return };
    let course = &city.city.races[k];
    let id = session.net.as_ref().map(|n| n.id);
    let state = session.races.get(&(k as u8)).cloned().unwrap_or_default();
    let Some(place) = state.racers.iter().position(|r| Some(r.id) == id) else {
        // Not heard back yet; or the race is on, and there is no place in it.
        racing.waiting -= shared::SIM_DT;
        if racing.waiting <= 0.0 {
            racing.mine = None;
            racing.reset();
            contest.now = Now::Free;
            player.lent = None;
            player.held = false;
        }
        return;
    };
    racing.waiting = 2.5;
    let own = profile.data.loadout;
    player.lent = (!state.geared).then(|| Loadout { glove: if own.glove.is_tool() { default() } else { own.glove }, left: default(), back: default(), leg: default(), hip: default(), ..own });
    racing.assisted |= player.bot.is_some() || player.tune != Tuning::default();
    if let Some(d) = &mut racing.delta {
        d.1 += shared::SIM_DT;
    }
    let go = match state.phase {
        Phase::Open => {
            if racing.since.is_some() {
                // The result has been up long enough: back to the line.
                racing.reset();
                contest.verdict = None;
                player.teleport(course.grid(place) + Vec3::Y * 0.05, course.start_yaw);
            }
            (racing.placed, player.held) = (false, false);
            player.sim.lock_safe = true;
            player.sim.safe_pos = course.grid(place) + Vec3::Y * 0.05;
            player.sim.safe_yaw = course.start_yaw;
            if player.sim.pos.distance(course.gates[0]) > 60.0 {
                session.say(format!("You left {}", course.name), NOTICE);
                racing.leave(&mut session);
                contest.now = Now::Free;
                player.lent = None;
                player.sim.lock_safe = false;
            }
            return;
        }
        Phase::Set { go } | Phase::Running { go } => go,
        Phase::Over { .. } => {
            racing.since = racing.since.map(|s| s + shared::SIM_DT);
            finish(&mut racing, &mut contest, &mut profile, &mut session, &city.city, k, &player, true);
            return;
        }
    };
    if !racing.placed {
        // To one's place on the grid; and alone, the house sends three along.
        racing.reset();
        racing.placed = true;
        racing.counted = 9;
        player.teleport(course.grid(place) + Vec3::Y * 0.05, course.start_yaw);
        if state.racers.len() == 1
            && let Some(Some(pace)) = contest.paces.races.get(k)
        {
            racing.rivals = HOUSE.iter().map(|(n, m)| (n.to_string(), Arc::new(at_pace(pace, m.time(pace.ms))))).collect();
        }
    }
    let left = go as f64 / 1000.0 - room.clock;
    if left > 0.0 {
        player.held = true;
        let n = left.ceil() as i32;
        if n < racing.counted && n <= 3 {
            racing.counted = n;
            trials.cues.push(Cue::Count);
        }
        return;
    }
    if racing.since.is_none() {
        racing.next = 1;
        player.held = false;
        trials.cues.push(Cue::Start);
    }
    let t = -left as f32;
    racing.since = Some(t);
    if racing.finished.is_some() {
        finish(&mut racing, &mut contest, &mut profile, &mut session, &city.city, k, &player, false);
        return;
    }
    // Falls lead back to the last ring.
    let g = racing.next - 1;
    player.sim.lock_safe = true;
    player.sim.safe_pos = course.gates[g] + Vec3::Y * 0.05;
    player.sim.safe_yaw = yaw_of(course.gates[racing.next] - course.gates[g]);
    if passed(was, pos, course.gates[racing.next]) {
        let i = racing.next;
        // Against the pace of gold.
        let d = contest.paces.races.get(k).and_then(|p| p.as_ref()?.splits.get(i - 1).map(|s| t - s * Medal::Gold.share()));
        racing.splits.push((t, d));
        racing.delta = d.map(|d| (d, 0.0));
        racing.next += 1;
        if racing.next == course.gates.len() {
            racing.finished = Some(t);
            player.sim.lock_safe = false;
        } else {
            trials.cues.push(Cue::Split(d));
        }
    }
}

/// Say how it went: as soon as one is through, and at the latest when all is over.
#[allow(clippy::too_many_arguments)]
fn finish(racing: &mut Racing, contest: &mut Contest, profile: &mut Profile, session: &mut Session, city: &City, k: usize, player: &Player, over: bool) {
    if racing.said {
        return;
    }
    let course = &city.races[k];
    let Some(t) = racing.finished else {
        if over {
            racing.said = true;
            contest.say(Verdict { title: course.name.into(), big: "NOT PLACED".into(), small: "The others were through long ago".into(), ..default() });
        }
        return;
    };
    racing.said = true;
    let ms = (t * 1000.0) as u32;
    let rows = racing.standings(city, session, player);
    let place = rows.iter().position(|r| r.me).unwrap_or(0) + 1;
    let medal = contest.paces.races.get(k).and_then(|p| Medal::of(ms, p.as_ref()?.ms));
    let mut xp = 0;
    if !racing.assisted {
        let base = trial_xp(course.gates.len(), false) * [200, 160, 130].get(place - 1).copied().unwrap_or(100) / 100;
        let bonus = medal.map_or(0, |m| medal_xp(course.level, m));
        xp = reward(profile, session, race_key(city.seed, course.name), medal, bonus, base, "race");
    }
    let nth = ["1ST", "2ND", "3RD"].get(place - 1).map_or(format!("{place}TH"), |s| s.to_string());
    contest.say(Verdict { title: course.name.into(), big: format!("{nth} OF {}", rows.len()), small: format_ms(ms), medal, good: place == 1, xp, age: 0.0 });
}
