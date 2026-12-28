//! In-world time trials: gates, splits, personal bests and the ghost.

use crate::corner::Sign;
use crate::args::save_dir;
use crate::city_view::CityRes;
use crate::player::Player;
use crate::profile::Profile;
use crate::rig::{self, Drive, RigInput, RigMeshes, Skin};
use crate::session::{NOTICE, Session};
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use shared::city::City;
use shared::movement::{Tuning, yaw_of};
use shared::protocol::format_ms;
use shared::trials::*;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cue {
    Start,
    /// Split time against the best, if there is one.
    Split(Option<f32>),
    Finish { best: bool },
}

#[derive(Resource, Default)]
pub struct Trials {
    pub best: Vec<Record>,
    runs: Vec<Run>,
    pub active: Option<usize>,
    recording: Vec<GhostSample>,
    /// For the HUD: last split delta and how long ago.
    pub delta: Option<(f32, f32)>,
    pub result: Option<(String, f32)>,
    pub cues: Vec<Cue>,
    /// Fair finishes waiting to be paid out: course, personal best?
    pub finished: Vec<(usize, bool)>,
    /// The built-in runner or changed tuning had a hand in this run.
    assisted: bool,
    dirty: bool,
    seed: u64,
}

impl Trials {
    fn file(seed: u64, course: usize) -> PathBuf {
        save_dir().join(format!("best-{seed}-{course}.bin"))
    }

    pub fn load(&mut self, city: &City) {
        let n = city.courses.len();
        *self = Self {
            best: (0..n)
                .map(|i| {
                    std::fs::read(Self::file(city.seed, i))
                        .ok()
                        .and_then(|d| shared::protocol::decode::<Record>(&d))
                        // Ignore records from an older layout of the course.
                        .filter(|r| r.splits.len() + 1 == city.courses[i].gates.len())
                        .unwrap_or_default()
                })
                .collect(),
            runs: vec![Run::default(); n],
            dirty: true,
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
        self.dirty = true;
    }
}

#[derive(Component)]
pub struct Gate {
    course: usize,
    index: usize,
}

/// The column of light over a gate, which always turns its flat side to the eye.
#[derive(Component)]
pub struct Beam;

/// Soft on both sides and at both ends: a glow in the air, not a tube.
fn beam() -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};
    let (mut pos, mut col, mut idx) = (vec![], vec![], vec![]);
    const ACROSS: [(f32, f32); 5] = [(-1.0, 0.0), (-0.35, 0.30), (0.0, 1.0), (0.35, 0.30), (1.0, 0.0)];
    const UP: [(f32, f32); 6] = [(0.0, 0.0), (6.0, 0.35), (16.0, 1.0), (45.0, 0.65), (75.0, 0.25), (100.0, 0.0)];
    for (y, a) in UP {
        for (x, b) in ACROSS {
            pos.push([x * 0.9, y, 0.0]);
            col.push([1.0, 1.0, 1.0, a * b]);
        }
    }
    let n = ACROSS.len() as u32;
    for r in 0..UP.len() as u32 - 1 {
        for k in 0..n - 1 {
            let a = r * n + k;
            idx.extend([a, a + 1, a + n, a + 1, a + n + 1, a + n]);
        }
    }
    let count = pos.len();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; count])
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
        .with_inserted_indices(Indices::U32(idx))
}

#[derive(Component)]
pub struct Ghost;

#[derive(Resource)]
pub struct GateAssets {
    ring: Handle<Mesh>,
    beam: Handle<Mesh>,
    next: Handle<StandardMaterial>,
    after: Handle<StandardMaterial>,
    start: Handle<StandardMaterial>,
    beam_mat: Handle<StandardMaterial>,
}

pub fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    rig_meshes: Res<RigMeshes>,
    city: Res<CityRes>,
    mut trials: ResMut<Trials>,
) {
    let mut glow = |c: LinearRgba, k: f32| {
        mats.add(StandardMaterial { base_color: Color::LinearRgba(c), emissive: c * k, fog_enabled: false, ..default() })
    };
    let next = glow(LinearRgba::rgb(1.0, 0.32, 0.03), 9.0);
    let after = glow(LinearRgba::rgb(0.5, 0.18, 0.04), 1.2);
    let start = glow(LinearRgba::rgb(0.05, 0.9, 0.75), 7.0);
    let beam_mat = mats.add(StandardMaterial {
        base_color: Color::srgba(0.10, 0.85, 0.75, 0.30),
        unlit: true,
        alpha_mode: AlphaMode::Add,
        cull_mode: None,
        fog_enabled: false,
        ..default()
    });
    commands.insert_resource(GateAssets {
        ring: meshes.add(Torus { minor_radius: 0.07, major_radius: 2.1 }.mesh().minor_resolution(10).major_resolution(48)),
        beam: meshes.add(beam()),
        next,
        after,
        start,
        beam_mat,
    });
    let ghost = rig::spawn(&mut commands, &rig_meshes, &mut mats, Skin::Ghost);
    commands.entity(ghost).insert((Ghost, Visibility::Hidden));
    trials.load(&city.city);
}

/// Advance the clock for the local player; runs right after each controller tick.
pub fn tick(mut trials: ResMut<Trials>, mut player: ResMut<Player>, city: Res<CityRes>, mut session: ResMut<Session>, mut last: Local<Option<(u8, Vec3)>>) {
    let t = &mut *trials;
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
    if let Some(r) = &mut t.result {
        r.1 += dt;
    }
    // Times are only comparable without gear: rings ignore a geared-up player,
    // and equipping something mid-run ends it.
    if !player.loadout.trial_legal() {
        if t.active.is_some() {
            session.say("Trial stopped: gear is not allowed in time trials", NOTICE);
            t.cancel();
        }
        player.sim.lock_safe = false;
        return;
    }
    t.assisted |= player.bot.is_some() || player.tune != Tuning::default();
    for c in 0..t.runs.len() {
        // Only one course at a time: others wait until this one ends.
        if t.active.is_some_and(|a| a != c) {
            continue;
        }
        let gates = &city.city.courses[c].gates;
        let Some(ev) = t.runs[c].update(gates, prev, pos, dt) else { continue };
        match ev {
            TrialEvent::Started => {
                t.active = Some(c);
                t.assisted = player.bot.is_some() || player.tune != Tuning::default();
                t.recording.clear();
                t.delta = None;
                t.result = None;
                t.dirty = true;
                t.cues.push(Cue::Start);
            }
            TrialEvent::Split(i, time) => {
                let d = t.best[c].splits.get(i - 1).map(|b| time - b);
                t.delta = d.map(|d| (d, 0.0));
                t.dirty = true;
                t.cues.push(Cue::Split(d));
            }
            TrialEvent::Finished(time) => {
                let ms = (time * 1000.0).round() as u32;
                let counts = !t.assisted;
                let best = counts && (t.best[c].ms == 0 || ms < t.best[c].ms);
                let name = city.city.courses[c].name;
                let text = if t.best[c].ms > 0 {
                    let d = ms as i64 - t.best[c].ms as i64;
                    format!("{}  ({}{:.3})", format_ms(ms), if d < 0 { "-" } else { "+" }, d.abs() as f32 / 1000.0)
                } else {
                    format_ms(ms)
                };
                t.result = Some((text, 0.0));
                if best {
                    session.say(format!("New personal best on {name}: {}", format_ms(ms)), NOTICE);
                    t.best[c] = Record { ms, splits: t.runs[c].splits.clone(), ghost: std::mem::take(&mut t.recording) };
                    let _ = std::fs::create_dir_all(save_dir());
                    if let Err(e) = std::fs::write(Trials::file(t.seed, c), shared::protocol::encode(&t.best[c])) {
                        warn!("record not saved: {e}");
                    }
                }
                if counts {
                    t.finished.push((c, best));
                }
                if !counts {
                    session.say("Practice run: not saved (runner or changed tuning)", NOTICE);
                } else if let Some(net) = &mut session.net {
                    net.finish(c as u8, ms);
                }
                t.active = None;
                t.dirty = true;
                t.cues.push(Cue::Finish { best });
            }
        }
    }
    if let Some(c) = t.active {
        let time = t.runs[c].time;
        if t.recording.last().is_none_or(|s| time - s.t >= GHOST_STEP) && t.recording.len() < 20_000 {
            t.recording.push(GhostSample { t: time, pos, yaw: player.yaw, state: player.sim.state });
        }
        // Falls put you back at the last ring with the clock still running.
        let gates = &city.city.courses[c].gates;
        let k = t.runs[c].next.saturating_sub(1);
        let to = gates[(k + 1).min(gates.len() - 1)] - gates[k];
        player.sim.lock_safe = true;
        player.sim.safe_pos = gates[k] + Vec3::Y * 0.05;
        player.sim.safe_yaw = yaw_of(to);
    } else {
        player.sim.lock_safe = false;
    }
}

/// Go to a course's start line.
pub fn go(player: &mut Player, trials: &mut Trials, profile: &mut Profile, city: &City, course: usize) {
    let c = &city.courses[course];
    trials.cancel();
    // Rings only count without active gear, so put it away.
    if !profile.data.loadout.trial_legal() {
        profile.data.loadout.left = default();
        profile.data.loadout.back = default();
        profile.touch();
    }
    player.teleport(c.path[0].pos + Vec3::Y * 0.05, c.start_yaw);
}

/// Rebuild the visible rings when the situation changes, and spin them.
pub fn gates(
    mut commands: Commands,
    mut trials: ResMut<Trials>,
    city: Res<CityRes>,
    assets: Res<GateAssets>,
    old: Query<Entity, With<Gate>>,
    mut rings: Query<(&Gate, &mut Transform), (Without<Beam>, Without<crate::player::MainCamera>)>,
    mut beams: Query<&mut Transform, (With<Beam>, Without<crate::player::MainCamera>)>,
    cam: Query<&Transform, With<crate::player::MainCamera>>,
    time: Res<Time>,
) {
    if let Ok(cam) = cam.single() {
        for mut t in &mut beams {
            // A sign to find the place by. Whoever is there does not need it.
            let to = (cam.translation - t.translation).with_y(0.0);
            let near = ((to.length() - 16.0) / 26.0).clamp(0.0, 1.0);
            t.rotation = Quat::from_rotation_y(to.x.atan2(to.z));
            t.scale = Vec3::new((near * (1.0 + to.length() * 0.004)).max(1e-3), 1.0, 1.0);
        }
    }
    for (g, mut t) in &mut rings {
        let pulse = 1.0 + ((time.elapsed_secs() * 3.0) + g.index as f32).sin() * 0.03;
        t.scale = Vec3::splat(pulse);
        let _ = g.course;
    }
    if !trials.dirty {
        return;
    }
    trials.dirty = false;
    for e in &old {
        commands.entity(e).despawn();
    }
    let mut ring = |course: usize, index: usize, mat: &Handle<StandardMaterial>, beam: bool| {
        let gates = &city.city.courses[course].gates;
        let at = gates[index] + Vec3::Y * GATE_LIFT;
        // Face along the course.
        let dir = if index + 1 < gates.len() { gates[index + 1] - gates[index] } else { gates[index] - gates[index - 1] };
        let dir = Vec3::new(dir.x, 0.0, dir.z).normalize_or(Vec3::X);
        let rot = Quat::from_rotation_arc(Vec3::Y, dir);
        commands.spawn((
            (Gate { course, index }, Sign),
            Mesh3d(assets.ring.clone()),
            MeshMaterial3d(mat.clone()),
            Transform::from_translation(at).with_rotation(rot),
            NotShadowCaster,
        ));
        if beam {
            commands.spawn((
                (Gate { course, index }, Sign),
                Mesh3d(assets.beam.clone()),
                MeshMaterial3d(assets.beam_mat.clone()),
                Transform::from_translation(at + Vec3::Y * 2.4),
                (Beam, NotShadowCaster, bevy::light::NotShadowReceiver),
            ));
        }
    };
    match trials.active {
        Some(c) => {
            let (next, n) = (trials.runs[c].next, city.city.courses[c].gates.len());
            if next < n {
                ring(c, next, &assets.next, true);
            }
            if next + 1 < n {
                ring(c, next + 1, &assets.after, false);
            }
        }
        None => {
            for c in 0..city.city.courses.len() {
                ring(c, 0, &assets.start, true);
            }
        }
    }
}

pub fn ghost(trials: Res<Trials>, mut q: Query<(&mut Transform, &mut Visibility, &mut Drive), With<Ghost>>, mut held: Local<(Option<shared::MoveState>, f32)>, time: Res<Time>, fixed: Res<Time<Fixed>>) {
    let Ok((mut tf, mut vis, mut drive)) = q.single_mut() else { return };
    let shown = trials.active.and_then(|c| trials.best[c].ghost_at(trials.runs[c].time + fixed.overstep_fraction() * shared::SIM_DT));
    let Some((s, vel)) = shown else {
        *vis = Visibility::Hidden;
        return;
    };
    if held.0 != Some(s.state) {
        *held = (Some(s.state), 0.0);
    }
    held.1 += time.delta_secs();
    *vis = Visibility::Inherited;
    tf.translation = s.pos;
    drive.0 = RigInput { state: s.state, vel, yaw: s.yaw, pitch: 0.0, since: held.1, spin: 0.0, riding: false, vault: None };
}
