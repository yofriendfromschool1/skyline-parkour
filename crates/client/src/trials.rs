//! In-world time trials: splits, personal bests with gear and without, and the ghosts to
//! run against.

use crate::args::save_dir;
use crate::city_view::CityRes;
use crate::contest::{Contest, Now, Verdict, reward};
use crate::player::Player;
use crate::profile::Profile;
use crate::races::Racing;
use crate::rig::{self, Drive, RigInput, RigMeshes, Skin};
use crate::session::{NOTICE, Session};
use crate::settings::Settings;
use bevy::prelude::*;
use shared::city::City;
use shared::movement::{Tuning, yaw_of};
use shared::pace::{Medal, at_pace};
use shared::progress::{medal_xp, trial_key, trial_xp};
use shared::protocol::format_ms;
use shared::trials::*;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cue {
    Start,
    /// Split time against the best, if there is one.
    Split(Option<f32>),
    Finish { best: bool },
    /// Three, two, one.
    Count,
}

#[derive(Resource, Default)]
pub struct Trials {
    /// Without gear, and with.
    pub best: Vec<[Record; 2]>,
    runs: Vec<Run>,
    pub active: Option<usize>,
    /// Whether the run under way counts as one with gear.
    pub geared: bool,
    recording: Vec<GhostSample>,
    /// Last split against the best, and how long ago.
    pub delta: Option<(f32, f32)>,
    /// Every split of this run, and what it was against the best.
    pub splits: Vec<(f32, Option<f32>)>,
    pub cues: Vec<Cue>,
    /// The built-in runner or changed tuning had a hand in this run.
    assisted: bool,
    seed: u64,
    /// The pace runner's run, stretched to the pace asked for.
    pacer: Option<(usize, Medal, Arc<Record>)>,
}

fn slug(name: &str) -> String {
    name.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect()
}

impl Trials {
    fn file(seed: u64, course: &str, geared: bool) -> PathBuf {
        save_dir().join(format!("best-{seed}-{}-{}.bin", slug(course), if geared { "geared" } else { "bare" }))
    }

    /// Where the first four courses had their times when courses went by number.
    fn old_file(seed: u64, course: &str) -> Option<PathBuf> {
        let k = ["Beginner Rooftop Sprint", "Downtown Wallrun Alley", "Crane & Cable Run", "Spire Ascent"].iter().position(|c| *c == course)?;
        Some(save_dir().join(format!("best-{seed}-{k}.bin")))
    }

    pub fn load(&mut self, city: &City) {
        let read = |f: PathBuf, gates: usize| {
            std::fs::read(f)
                .ok()
                .and_then(|d| shared::protocol::decode::<Record>(&d))
                // Ignore records from an older layout of the course.
                .filter(|r| r.splits.len() + 1 == gates)
        };
        let clean = cfg!(test);
        *self = Self {
            best: city
                .courses
                .iter()
                .map(|c| {
                    let n = c.gates.len();
                    if clean {
                        // No times on record, whatever is on this computer.
                        return default();
                    }
                    let bare = read(Self::file(city.seed, c.name, false), n).or_else(|| read(Self::old_file(city.seed, c.name)?, n));
                    [bare.unwrap_or_default(), read(Self::file(city.seed, c.name, true), n).unwrap_or_default()]
                })
                .collect(),
            runs: vec![Run::default(); city.courses.len()],
            seed: city.seed,
            ..default()
        };
    }

    pub fn time(&self) -> Option<f32> {
        self.active.map(|c| self.runs[c].time)
    }

    pub fn next_gate(&self) -> usize {
        self.active.map_or(0, |c| self.runs[c].next)
    }

    pub fn cancel(&mut self) {
        for r in &mut self.runs {
            r.reset();
        }
        self.active = None;
        self.delta = None;
        self.splits.clear();
    }

    fn record(&self, c: usize) -> &Record {
        &self.best[c][self.geared as usize]
    }
}

/// Advance the clock for the local player; runs right after each controller tick.
#[allow(clippy::too_many_arguments)]
pub fn tick(
    mut trials: ResMut<Trials>,
    mut contest: ResMut<Contest>,
    mut player: ResMut<Player>,
    city: Res<CityRes>,
    mut session: ResMut<Session>,
    mut profile: ResMut<Profile>,
    mut last: Local<Option<(u8, Vec3)>>,
) {
    let t = &mut *trials;
    if t.runs.len() != city.city.courses.len() {
        t.load(&city.city);
    }
    let pos = player.sim.anchor();
    let warp = player.warp;
    let prev = match *last {
        Some((w, p)) if w == warp => p,
        _ => pos,
    };
    *last = Some((warp, pos));
    let dt = shared::SIM_DT;
    if let Some(d) = &mut t.delta {
        d.1 += dt;
    }
    let only = match contest.now {
        Now::Free => None,
        Now::Trial(c, _) => Some(c),
        // Something else is going on: rings mean nothing now.
        _ => {
            if t.active.is_some() {
                t.cancel();
            }
            return;
        }
    };
    let geared = !player.loadout.trial_legal();
    t.assisted |= player.bot.is_some() || player.tune != Tuning::default();
    for c in 0..t.runs.len() {
        // Only one course at a time: others wait until this one ends.
        if t.active.is_some_and(|a| a != c) || only.is_some_and(|o| o != c) {
            continue;
        }
        let course = &city.city.courses[c];
        if !course.kit.worn(&player.loadout) {
            if t.active == Some(c) {
                session.say(format!("{} cannot be finished without the {}", course.name, course.kit.name()), NOTICE);
                t.cancel();
            }
            continue;
        }
        let gates = &course.gates;
        let Some(ev) = t.runs[c].update(gates, prev, pos, dt) else { continue };
        match ev {
            TrialEvent::Started => {
                t.active = Some(c);
                t.geared = geared;
                t.assisted = player.bot.is_some() || player.tune != Tuning::default();
                t.recording.clear();
                t.splits.clear();
                t.delta = None;
                contest.verdict = None;
                t.cues.push(Cue::Start);
            }
            TrialEvent::Split(i, time) => {
                let d = t.record(c).splits.get(i - 1).map(|b| time - b);
                t.delta = d.map(|d| (d, 0.0));
                t.splits.push((time, d));
                t.cues.push(Cue::Split(d));
            }
            TrialEvent::Finished(time) => {
                let ms = (time * 1000.0).round() as u32;
                let counts = !t.assisted;
                let old = t.record(c).ms;
                let best = counts && (old == 0 || ms < old);
                let medal = contest.paces.courses.get(c).and_then(|p| Medal::of(ms, p.as_ref()?.ms));
                let small = if !counts {
                    "Practice: the runner or changed tuning helped".to_string()
                } else if old == 0 {
                    "First time on record".into()
                } else {
                    let d = ms as i64 - old as i64;
                    format!("{}{:.3} s against your best", if d < 0 { "-" } else { "+" }, d.abs() as f32 / 1000.0)
                };
                if best {
                    let splits = t.runs[c].splits.clone();
                    t.best[c][t.geared as usize] = Record { ms, splits, ghost: std::mem::take(&mut t.recording) };
                    if !cfg!(test) {
                        let _ = std::fs::create_dir_all(save_dir());
                        if let Err(e) = std::fs::write(Trials::file(t.seed, course.name, t.geared), shared::protocol::encode(t.record(c))) {
                            warn!("record not saved: {e}");
                        }
                    }
                }
                let mut xp = 0;
                if counts {
                    let bonus = medal.map_or(0, |m| medal_xp(course.level, m));
                    xp = reward(&mut profile, &mut session, trial_key(city.city.seed, course.name, t.geared), medal, bonus, trial_xp(gates.len(), best), if best { "personal best" } else { "time trial" });
                    if let Some(net) = &mut session.net {
                        net.finish(c as u8, t.geared, ms);
                    }
                }
                let title = format!("{}   {}", course.name, if t.geared { "GEARED" } else { "GEARLESS" });
                contest.say(Verdict { title, big: format_ms(ms), small, medal: medal.filter(|_| counts), good: best || medal.is_some(), xp, age: 0.0 });
                t.active = None;
                t.cues.push(Cue::Finish { best });
            }
        }
    }
    if let Some(c) = t.active {
        if geared && !t.geared {
            t.geared = true;
            session.say("Gear on: this run counts as geared", NOTICE);
        }
        let time = t.runs[c].time;
        if t.recording.last().is_none_or(|s| time - s.t >= GHOST_STEP) && t.recording.len() < 20_000 {
            t.recording.push(GhostSample { t: time, pos, yaw: player.yaw, state: player.sim.state });
        }
        // Falls put you back at the last ring with the clock still running. From a ring in
        // the air, that is the last one with a floor.
        let gates = &city.city.courses[c].gates;
        let k = last_floor(&city.city, c, t.runs[c].next.saturating_sub(1));
        let to = gates[(k + 1).min(gates.len() - 1)] - gates[k];
        player.sim.lock_safe = true;
        player.sim.safe_pos = gates[k] + Vec3::Y * 0.05;
        player.sim.safe_yaw = yaw_of(to);
    } else {
        player.sim.lock_safe = false;
    }
}

/// The last ring up to this one that hangs over something to stand on.
fn last_floor(city: &City, course: usize, k: usize) -> usize {
    let c = &city.courses[course];
    let in_air = |g: &Vec3| c.path.iter().any(|w| w.leg == shared::bot::Leg::Glide && w.pos == *g);
    (0..=k).rev().find(|i| !in_air(&c.gates[*i])).unwrap_or(0)
}

// --- ghosts --------------------------------------------------------------------------

/// Runs to show, and how far into them it is; and what to call them.
#[derive(Resource, Default)]
pub struct Ghosts {
    pub on: [Option<(Arc<Record>, f32, String)>; GHOSTS],
    /// Where each is, for labels.
    pub at: [Option<Vec3>; GHOSTS],
}

pub const GHOSTS: usize = 3;

#[derive(Component)]
pub struct Ghost(usize);

pub fn setup(mut commands: Commands, mut mats: ResMut<Assets<StandardMaterial>>, rig_meshes: Res<RigMeshes>) {
    for k in 0..GHOSTS {
        let ghost = rig::spawn(&mut commands, &rig_meshes, &mut mats, Skin::Ghost);
        commands.entity(ghost).try_insert((Ghost(k), Visibility::Hidden));
    }
}

/// Decide who runs along.
pub fn cast(mut trials: ResMut<Trials>, contest: Res<Contest>, racing: Res<Racing>, settings: Res<Settings>, mut ghosts: ResMut<Ghosts>, mut own: Local<Option<(usize, bool, u32, Arc<Record>)>>) {
    let t = &mut *trials;
    let mut on: [Option<(Arc<Record>, f32, String)>; GHOSTS] = default();
    if let Some(c) = t.active {
        let time = t.runs[c].time;
        let best = t.record(c);
        if settings.gameplay.best_ghost && best.ms > 0 {
            if own.as_ref().is_none_or(|o| (o.0, o.1, o.2) != (c, t.geared, best.ms)) {
                *own = Some((c, t.geared, best.ms, Arc::new(best.clone())));
            }
            on[0] = own.as_ref().map(|o| (o.3.clone(), time, "Your best".into()));
        }
        if let (Some(m), Some(Some(pace))) = (settings.gameplay.pacer.medal(), contest.paces.courses.get(c)) {
            if t.pacer.as_ref().is_none_or(|p| (p.0, p.1) != (c, m)) {
                t.pacer = Some((c, m, Arc::new(at_pace(pace, m.time(pace.ms)))));
            }
            on[1] = t.pacer.as_ref().map(|p| (p.2.clone(), time, settings.gameplay.pacer.label().into()));
        }
    } else if let Some(time) = racing.time() {
        for (slot, (name, r)) in on.iter_mut().zip(&racing.rivals) {
            *slot = Some((r.clone(), time, name.clone()));
        }
    }
    ghosts.on = on;
}

pub fn ghost(mut ghosts: ResMut<Ghosts>, mut q: Query<(&Ghost, &mut Transform, &mut Visibility, &mut Drive)>, mut held: Local<[(Option<shared::MoveState>, f32); GHOSTS]>, time: Res<Time>, fixed: Res<Time<Fixed>>) {
    let ghosts = &mut *ghosts;
    for (g, mut tf, mut vis, mut drive) in &mut q {
        let k = g.0;
        let shown = ghosts.on[k].as_ref().and_then(|(r, t, _)| r.ghost_at(t + fixed.overstep_fraction() * shared::SIM_DT));
        ghosts.at[k] = shown.as_ref().map(|s| s.0.pos);
        let Some((s, vel)) = shown else {
            vis.set_if_neq(Visibility::Hidden);
            continue;
        };
        if held[k].0 != Some(s.state) {
            held[k] = (Some(s.state), 0.0);
        }
        held[k].1 += time.delta_secs();
        vis.set_if_neq(Visibility::Inherited);
        tf.translation = s.pos;
        drive.0 = RigInput { state: s.state, vel, yaw: s.yaw, pitch: 0.0, since: held[k].1, spin: 0.0, riding: false, vault: None, show: 0.0 };
    }
}
