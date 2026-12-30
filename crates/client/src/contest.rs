//! What somebody is in the middle of: a trial, a mission, a race, a lesson or nothing.
//! One thing at a time. The rings and beacons that show the way are here, too, and the
//! verdict at the end.

use crate::binds::Action;
use crate::city_view::CityRes;
use crate::corner::Sign;
use crate::hud::ChatBox;
use crate::menu::{Menu, Page};
use crate::missions::Jobs;
use crate::player::{Focus, MainCamera, Player};
use crate::profile::Profile;
use crate::races::Racing;
use crate::school::School;
use crate::session::{NOTICE, Session};
use crate::settings::Settings;
use crate::trials::Trials;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use shared::city::City;
use shared::loadout::Loadout;
use shared::pace::{Medal, Paces};
use shared::progress::Unlock;
use shared::trials::GATE_LIFT;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Now {
    #[default]
    Free,
    /// Which course, and whether with gear.
    Trial(usize, bool),
    Mission(usize),
    Race(usize),
    /// Stage and lesson.
    Lesson(usize, usize),
}

/// How it went.
#[derive(Clone, Debug, Default)]
pub struct Verdict {
    pub title: String,
    /// The time or the place, large.
    pub big: String,
    /// What it means: against the best, or why it ended.
    pub small: String,
    pub medal: Option<Medal>,
    pub good: bool,
    pub xp: u32,
    pub age: f32,
}

/// Seconds a verdict stays.
pub const STAYS: f32 = 9.0;

#[derive(Resource, Default)]
pub struct Contest {
    pub now: Now,
    pub paces: Paces,
    seed: Option<(u64, shared::GameMode, bool)>,
    pub verdict: Option<Verdict>,
    /// How long there has been nothing under way since the last start line.
    idle: f32,
}

impl Contest {
    /// Know the times to beat in this city (keyed by BOTH seed and GameMode).
    pub fn learn(&mut self, city: &City) {
        let key = (city.seed, city.mode, city.is_lava_map);
        if self.seed == Some(key) {
            return;
        }
        let began = std::time::Instant::now();
        *self = Self { paces: Paces::of(city, &city.world()), seed: Some(key), ..default() };
        info!("the runner has run everything once in {:.0} ms", began.elapsed().as_secs_f32() * 1000.0);
    }

    pub fn say(&mut self, v: Verdict) {
        self.verdict = Some(v);
    }
}

/// Give XP for a medal and a run, and say what it opens. Returns the XP.
pub fn reward(profile: &mut Profile, session: &mut Session, key: String, medal: Option<Medal>, bonus: u32, base: u32, why: &str) -> u32 {
    let news: Option<Vec<Unlock>> = medal.and_then(|m| profile.data.award(key, m));
    let xp = base + if news.is_some() { bonus } else { 0 };
    profile.earn(xp, why, session);
    for n in news.into_iter().flatten() {
        session.say(n.0, NOTICE);
    }
    profile.touch();
    xp
}

/// Everything that can be under way, for whoever starts or stops something.
pub struct Table<'a> {
    pub contest: &'a mut Contest,
    pub trials: &'a mut Trials,
    pub jobs: &'a mut Jobs,
    pub racing: &'a mut Racing,
    pub school: &'a mut School,
    pub player: &'a mut Player,
    pub session: &'a mut Session,
    pub profile: &'a Profile,
    pub city: &'a City,
    pub opened: Option<&'a mut crate::doors::Opened>,
}

impl Table<'_> {
    /// Drop whatever is going on.
    pub fn clear(&mut self) {
        self.trials.cancel();
        self.jobs.stop();
        self.school.stop();
        self.racing.leave(self.session);
        self.contest.now = Now::Free;
        self.contest.verdict = None;
        self.contest.idle = 0.0;
        self.player.lent = None;
        self.player.held = false;
        self.player.bot = None;
        self.player.sim.lock_safe = false;
    }

    /// One's own things without anything that counts as gear.
    fn bare(&self) -> Loadout {
        let own = self.profile.data.loadout;
        Loadout { glove: if own.glove.is_tool() { default() } else { own.glove }, left: default(), back: default(), leg: default(), hip: default(), ..own }
    }

    pub fn start(&mut self, what: Now) {
        self.clear();
        if let Some(o) = self.opened.as_deref_mut() {
            o.request_reset();
        }
        self.contest.now = what;
        let own = self.profile.data.loadout;
        match what {
            Now::Free => {}
            Now::Trial(c, geared) => {
                let course = &self.city.courses[c];
                let mut worn = if geared { own } else { self.bare() };
                course.kit.wear(&mut worn);
                self.player.lent = Some(worn);
                self.player.teleport(course.path[0].pos + Vec3::Y * 0.05, course.start_yaw);
            }
            Now::Mission(m) => {
                let mission = &self.city.missions[m];
                self.player.lent = mission.rules.gearless.then(|| self.bare());
                self.player.teleport(mission.start + Vec3::Y * 0.05, mission.start_yaw);
                self.jobs.begin(m, self.contest.paces.missions.get(m).copied().flatten());
            }
            Now::Race(r) => self.racing.join(r, self.city, self.session, self.player),
            Now::Lesson(s, l) => self.school.begin(s, l, self.city, self.player),
        }
    }

    /// Once more from the beginning.
    pub fn again(&mut self) {
        let now = match (self.contest.now, self.trials.active) {
            // Off through a ring on the way past, without having been sent there.
            (Now::Free, Some(c)) => Now::Trial(c, self.trials.geared),
            (Now::Free, None) => {
                let here = self.player.sim.pos;
                let gate = |i: &usize| self.city.courses[*i].gates[0].distance(here);
                let nearest = (0..self.city.courses.len()).min_by(|a, b| gate(a).total_cmp(&gate(b))).unwrap_or(0);
                Now::Trial(nearest, !self.profile.data.loadout.trial_legal())
            }
            (Now::Race(_), _) if self.racing.crowd(self.session) > 1 => {
                self.session.say("The others are still racing: respawn puts you back at the last ring", NOTICE);
                return;
            }
            (now, _) => now,
        };
        self.start(now);
    }
}

/// All of it as a system parameter.
#[derive(bevy::ecs::system::SystemParam)]
pub struct Stage<'w> {
    pub contest: ResMut<'w, Contest>,
    pub trials: ResMut<'w, Trials>,
    pub jobs: ResMut<'w, Jobs>,
    pub racing: ResMut<'w, Racing>,
    pub school: ResMut<'w, School>,
    pub player: ResMut<'w, Player>,
    pub session: ResMut<'w, Session>,
    pub profile: ResMut<'w, Profile>,
    pub city: Res<'w, CityRes>,
    pub opened: Option<ResMut<'w, crate::doors::Opened>>,
}

impl Stage<'_> {
    pub fn table(&mut self) -> Table<'_> {
        Table {
            contest: &mut self.contest,
            trials: &mut self.trials,
            jobs: &mut self.jobs,
            racing: &mut self.racing,
            school: &mut self.school,
            player: &mut self.player,
            session: &mut self.session,
            profile: &self.profile,
            city: &self.city.city,
            opened: self.opened.as_deref_mut(),
        }
    }
}

/// The keys for all this, while playing.
pub fn keys(mut stage: Stage, (keys, mouse): (Res<ButtonInput<KeyCode>>, Res<ButtonInput<MouseButton>>), settings: Res<Settings>, chat: Res<ChatBox>, focus: Res<Focus>, mut menu: ResMut<Menu>, mut tab: ResMut<crate::board::Board>) {
    use crate::board::Tab;
    let hit = |a: Action| settings.binds.just_pressed(a, &keys, &mouse);
    let boards = [(Action::TrialBoard, Tab::Trials), (Action::MissionBoard, Tab::Missions), (Action::RaceBoard, Tab::Races)];
    if menu.page == Page::Board && !chat.open {
        // The key that opened it closes it; the others turn to their own page.
        if let Some((_, t)) = boards.into_iter().find(|b| hit(b.0)) {
            if tab.tab == t {
                menu.open(Page::Closed);
            } else {
                tab.turn_to(t);
            }
        }
        return;
    }
    if !focus.game || chat.open {
        return;
    }
    if hit(Action::RestartTrial) {
        stage.table().again();
        return;
    }
    // In a lobby the key for races says that one is ready.
    if hit(Action::RaceBoard) && stage.racing.ready_key(&mut stage.session) {
        return;
    }
    if let Some((_, t)) = boards.into_iter().find(|b| hit(b.0)) {
        tab.open_at(t, &stage.city.city, stage.player.sim.pos);
        menu.open(Page::Board);
    }
}

/// 5-slot saved positions: Quick-Save (`K`), Quick-Load (`L`), cycle slot (`O`), direct select (`Numpad1..5`, or `Digit1..5` in Reborn).
pub fn saved_positions_input(
    mut commands: Commands,
    mut stage: Stage,
    (keys, mouse): (Res<ButtonInput<KeyCode>>, Res<ButtonInput<MouseButton>>),
    settings: Res<Settings>,
    chat: Res<ChatBox>,
    focus: Res<Focus>,
    menu: Res<Menu>,
    (mut feed, active_mode): (ResMut<crate::hud::Feed>, Option<Res<crate::modes_client::ActiveMode>>),
    sounds: Option<Res<crate::audio::Sounds>>,
) {
    if !focus.game || chat.open || menu.page != Page::Closed {
        return;
    }
    if active_mode.as_ref().is_some_and(|a| a.is_ranked()) {
        if settings.binds.just_pressed(Action::SavePosition, &keys, &mouse) || settings.binds.just_pressed(Action::LoadPosition, &keys, &mouse) {
            feed.ping_save("Saved Positions locked in Ranked", crate::ui::RED);
        }
        return;
    }
    let mode = stage.city.city.mode;
    let key = shared::progress::saved_key(mode, stage.city.city.seed);
    let hit = |a: Action| settings.binds.just_pressed(a, &keys, &mouse);

    // Direct slot selection: Numpad1..5 always, Digit1..5 in Reborn mode.
    let numpads = [KeyCode::Numpad1, KeyCode::Numpad2, KeyCode::Numpad3, KeyCode::Numpad4, KeyCode::Numpad5];
    let digits = [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4, KeyCode::Digit5];
    let mut picked = numpads.iter().position(|k| keys.just_pressed(*k));
    if picked.is_none() && mode == shared::GameMode::Reborn {
        picked = digits.iter().position(|k| keys.just_pressed(*k));
    }
    if let Some(idx) = picked {
        let slots = stage.profile.data.saved_positions.entry(key.clone()).or_default();
        slots.active = idx;
        feed.ping_save(
            format!("SLOT {}", idx + 1),
            if slots.get(idx).is_some() { crate::ui::CYAN } else { crate::ui::PALE },
        );
        if let Some(s) = sounds.as_deref() {
            crate::audio::play(&mut commands, s, crate::audio::Sfx::Click, settings.audio.master, 1.0);
        }
        return;
    }

    if hit(Action::NextSaveSlot) {
        let slots = stage.profile.data.saved_positions.entry(key.clone()).or_default();
        slots.active = (slots.active + 1) % shared::saved_pos::SAVE_SLOTS;
        let idx = slots.active;
        feed.ping_save(
            format!("SLOT {}", idx + 1),
            if slots.get(idx).is_some() { crate::ui::CYAN } else { crate::ui::PALE },
        );
        if let Some(s) = sounds.as_deref() {
            crate::audio::play(&mut commands, s, crate::audio::Sfx::Click, settings.audio.master, 1.0);
        }
        return;
    }

    if hit(Action::SavePosition) {
        let sim_snapshot = stage.player.sim.clone();
        let slots = stage.profile.data.saved_positions.entry(key.clone()).or_default();
        let active = slots.active;
        match slots.save(active, &sim_snapshot) {
            Ok(_) => {
                stage.profile.touch();
                feed.ping_save(format!("SAVED SLOT {}", active + 1), crate::ui::GREEN);
                if let Some(s) = sounds.as_deref() {
                    crate::audio::play(&mut commands, s, crate::audio::Sfx::Ring, settings.audio.master, 1.15);
                }
            }
            Err(reason) => {
                feed.ping_save(reason.message(), crate::ui::AMBER);
                if let Some(s) = sounds.as_deref() {
                    crate::audio::play(&mut commands, s, crate::audio::Sfx::Miss, settings.audio.master, 1.0);
                }
            }
        }
        return;
    }

    if hit(Action::LoadPosition) {
        let active_and_saved = stage.profile.data.saved_positions.get(&key).map(|s| (s.active, s.get(s.active)));
        let Some((active, Some(saved))) = active_and_saved else {
            let slot_n = active_and_saved.map_or(1, |a| a.0 + 1);
            feed.ping_save(format!("SLOT {slot_n} EMPTY"), crate::ui::AMBER);
            if let Some(s) = sounds.as_deref() {
                crate::audio::play(&mut commands, s, crate::audio::Sfx::Miss, settings.audio.master, 1.0);
            }
            return;
        };
        let was_active = stage.contest.now != Now::Free || stage.trials.active.is_some();
        stage.table().clear();
        stage.player.teleport(saved.pos, saved.yaw);
        stage.player.pitch = saved.pitch;
        stage.player.sim.pitch = saved.pitch;
        stage.player.sim.grounded_time = 0.0;
        let msg = if was_active {
            format!("LOADED SLOT {} (run cancelled)", active + 1)
        } else {
            format!("LOADED SLOT {}", active + 1)
        };
        feed.ping_save(msg, crate::ui::CYAN);
        if let Some(s) = sounds.as_deref() {
            crate::audio::play(&mut commands, s, crate::audio::Sfx::Respawn, settings.audio.master, 1.0);
        }
    }
}

/// Things that end by themselves.
pub fn settle(mut stage: Stage, time: Res<Time>) {
    let s = &mut stage;
    let dt = time.delta_secs();
    let contest = &mut *s.contest;
    if let Some(v) = &mut contest.verdict {
        v.age += dt;
        if v.age > STAYS {
            contest.verdict = None;
        }
    }
    // Sent to a start line and then gone somewhere else, or done and still here: what was
    // lent goes back.
    let away = match contest.now {
        Now::Trial(c, _) if s.trials.active.is_none() => {
            let line = s.city.city.courses[c].gates[0];
            contest.verdict.is_none() && s.player.sim.pos.distance(line) > 45.0
        }
        Now::Mission(_) => s.jobs.idle(),
        _ => false,
    };
    contest.idle = if away { contest.idle + dt } else { 0.0 };
    if contest.idle > 1.5 {
        s.table().clear();
    }
}

// --- rings and beacons ----------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sort {
    /// To be passed now, and after that.
    Next,
    After,
    /// Start lines, by what starts there.
    Trial,
    Mission,
    Race,
    /// Where a mission wants somebody.
    Goal,
}

/// Something that shows the way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    pub at: Vec3,
    /// Along the course.
    pub ahead: Vec3,
    pub sort: Sort,
    pub beam: bool,
}

#[derive(Component)]
pub struct Ring(f32);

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

/// A pad of light on the ground: rings in rings, brightest at the rim.
fn pad() -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};
    let (mut pos, mut col, mut idx) = (vec![], vec![], vec![]);
    const N: u32 = 48;
    const BANDS: [(f32, f32, f32, f32); 5] = [(0.0, 1.30, 0.05, 0.16), (1.36, 1.46, 0.9, 0.9), (1.52, 1.95, 0.12, 0.30), (1.98, 2.10, 1.0, 1.0), (2.10, 2.75, 0.30, 0.0)];
    for (r0, r1, a, b) in BANDS {
        let first = pos.len() as u32;
        for k in 0..=N {
            let (s, c) = (k as f32 / N as f32 * std::f32::consts::TAU).sin_cos();
            for (r, v) in [(r0, a), (r1, b)] {
                pos.push([c * r, 0.0, s * r]);
                col.push([1.0, 1.0, 1.0, v]);
            }
        }
        for k in 0..N {
            let i = first + k * 2;
            idx.extend([i, i + 2, i + 1, i + 1, i + 2, i + 3]);
        }
    }
    let count = pos.len();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; count])
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
        .with_inserted_indices(Indices::U32(idx))
}

/// What each sort of mark is made of: ring or not, colour, glow.
fn paint(s: Sort) -> (LinearRgba, f32) {
    match s {
        Sort::Next => (LinearRgba::rgb(1.0, 0.32, 0.03), 9.0),
        Sort::After => (LinearRgba::rgb(0.5, 0.18, 0.04), 1.2),
        Sort::Trial => (LinearRgba::rgb(0.05, 0.9, 0.75), 7.0),
        Sort::Mission => (LinearRgba::rgb(1.0, 0.72, 0.08), 6.0),
        Sort::Race => (LinearRgba::rgb(0.95, 0.12, 0.42), 7.0),
        Sort::Goal => (LinearRgba::rgb(1.0, 0.72, 0.08), 9.0),
    }
}

const SORTS: [Sort; 6] = [Sort::Next, Sort::After, Sort::Trial, Sort::Mission, Sort::Race, Sort::Goal];

#[derive(Resource)]
pub struct MarkAssets {
    ring: Handle<Mesh>,
    beam: Handle<Mesh>,
    pad: Handle<Mesh>,
    solid: Vec<Handle<StandardMaterial>>,
    light: Vec<Handle<StandardMaterial>>,
}

pub fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>) {
    let solid = SORTS.map(|s| {
        let (c, k) = paint(s);
        mats.add(StandardMaterial { base_color: Color::LinearRgba(c), emissive: c * k, fog_enabled: false, ..default() })
    });
    let light = SORTS.map(|s| {
        let c = paint(s).0;
        mats.add(StandardMaterial { base_color: Color::LinearRgba(c.with_alpha(0.36)), unlit: true, alpha_mode: AlphaMode::Add, cull_mode: None, fog_enabled: false, depth_bias: 60.0, ..default() })
    });
    commands.insert_resource(MarkAssets {
        ring: meshes.add(Torus { minor_radius: 0.07, major_radius: 2.1 }.mesh().minor_resolution(10).major_resolution(48)),
        beam: meshes.add(beam()),
        pad: meshes.add(pad()),
        solid: solid.to_vec(),
        light: light.to_vec(),
    });
}

/// How far off start lines show their light.
const SEEN: f32 = 420.0;

/// Everything there is to see of what is going on, or of what could be.
fn marks(now: Now, city: &City, trials: &Trials, jobs: &Jobs, racing: &Racing, school: &School, here: Vec3) -> Vec<Mark> {
    let along = |g: &[Vec3], i: usize| if i + 1 < g.len() { g[i + 1] - g[i] } else { g[i] - g[i - 1] };
    let ring = |g: &[Vec3], i: usize, sort: Sort, beam: bool| Mark { at: g[i], ahead: along(g, i), sort, beam };
    let course = |g: &[Vec3], next: usize| {
        let mut v = vec![];
        if next < g.len() {
            v.push(ring(g, next, Sort::Next, true));
        }
        if next + 1 < g.len() {
            v.push(ring(g, next + 1, Sort::After, false));
        }
        v
    };
    if let Some(c) = trials.active {
        return course(&city.courses[c].gates, trials.next_gate());
    }
    match now {
        Now::Trial(c, _) => vec![ring(&city.courses[c].gates, 0, Sort::Trial, true)],
        Now::Mission(m) => jobs.goal(&city.missions[m]).map(|at| Mark { at, ahead: Vec3::X, sort: Sort::Goal, beam: true }).into_iter().collect(),
        Now::Race(r) => course(&city.races[r].gates, racing.next_gate()),
        Now::Lesson(..) => school.lesson(city).map(|l| Mark { at: l.ring, ahead: l.ring - l.start, sort: Sort::Next, beam: true }).into_iter().collect(),
        Now::Free => {
            let near = |p: Vec3| p.distance(here) < SEEN;
            let line = |g: &[Vec3], sort| ring(g, 0, sort, true);
            let mut v: Vec<Mark> = city.courses.iter().filter(|c| near(c.gates[0])).map(|c| line(&c.gates, Sort::Trial)).collect();
            v.extend(city.races.iter().filter(|c| near(c.gates[0])).map(|c| line(&c.gates, Sort::Race)));
            v.extend(city.missions.iter().filter(|m| near(m.start)).map(|m| Mark { at: m.start, ahead: Vec3::X, sort: Sort::Mission, beam: true }));
            v
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn show(
    mut commands: Commands,
    (contest, trials, jobs, racing, school): (Res<Contest>, Res<Trials>, Res<Jobs>, Res<Racing>, Res<School>),
    (city, player, assets): (Res<CityRes>, Res<Player>, Res<MarkAssets>),
    old: Query<Entity, With<Ring>>,
    mut rings: Query<(&Ring, &mut Transform), (Without<Beam>, Without<MainCamera>)>,
    mut beams: Query<&mut Transform, (With<Beam>, Without<MainCamera>)>,
    cam: Query<&Transform, With<MainCamera>>,
    time: Res<Time>,
    mut shown: Local<Option<Vec<Mark>>>,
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
    for (r, mut t) in &mut rings {
        t.scale = Vec3::splat(1.0 + (time.elapsed_secs() * 3.0 + r.0).sin() * 0.03);
    }
    let want = marks(contest.now, &city.city, &trials, &jobs, &racing, &school, player.sim.pos);
    if shown.as_ref() == Some(&want) {
        return;
    }
    for e in &old {
        commands.entity(e).try_despawn();
    }
    for (k, m) in want.iter().enumerate() {
        let look = SORTS.iter().position(|s| *s == m.sort).expect("every sort has a look");
        let at = m.at + Vec3::Y * GATE_LIFT;
        let dir = m.ahead.with_y(0.0).normalize_or(Vec3::X);
        // Missions begin and end on the ground; everything else is a ring to go through.
        if !matches!(m.sort, Sort::Mission | Sort::Goal) {
            commands.spawn(((Ring(k as f32), Sign), Mesh3d(assets.ring.clone()), MeshMaterial3d(assets.solid[look].clone()), Transform::from_translation(at).with_rotation(Quat::from_rotation_arc(Vec3::Y, dir)), NotShadowCaster));
        }
        if !matches!(m.sort, Sort::Next | Sort::After) {
            commands.spawn(((Ring(k as f32), Sign), Mesh3d(assets.pad.clone()), MeshMaterial3d(assets.light[look].clone()), Transform::from_translation(m.at + Vec3::Y * 0.05), (NotShadowCaster, bevy::light::NotShadowReceiver)));
        }
        if m.beam {
            commands.spawn(((Ring(k as f32), Sign), Mesh3d(assets.beam.clone()), MeshMaterial3d(assets.light[look].clone()), Transform::from_translation(at + Vec3::Y * 2.4), (Beam, NotShadowCaster, bevy::light::NotShadowReceiver)));
        }
    }
    *shown = Some(want);
}

/// Learn the city's times at the start and after a change of city.
pub fn learn(mut contest: ResMut<Contest>, mut trials: ResMut<Trials>, city: Res<CityRes>) {
    if city.is_changed() {
        contest.learn(&city.city);
        trials.load(&city.city);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{Board, Press, Tab};
    use crate::harness::Game;
    use shared::loadout::LeftGear;
    use shared::movement::MoveEvent;
    use shared::tricks::Trick;

    fn contest(g: &Game) -> &Contest {
        g.app.world().resource()
    }

    fn press(g: &mut Game, want: Press) {
        let e = g.app.world_mut().query::<(Entity, &Press)>().iter(g.app.world()).find(|p| *p.1 == want).unwrap_or_else(|| panic!("no {want:?} on screen")).0;
        let at = g.place(e).expect("on screen").center();
        g.click_at(at, MouseButton::Left);
    }

    /// Put the runner somewhere as if they had run there.
    fn be_at(g: &mut Game, p: Vec3) {
        let mut pl = g.app.world_mut().resource_mut::<Player>();
        pl.sim.pos = p;
        pl.sim.vel = Vec3::ZERO;
    }

    #[test]
    fn keys_open_their_page_turn_to_another_and_close() {
        let mut g = Game::playing();
        for (key, title, line) in [(KeyCode::KeyB, "TIME TRIALS", "Spire Ascent"), (KeyCode::KeyM, "MISSIONS", "Plaza Parcel"), (KeyCode::KeyN, "RACES", "Neon Circuit")] {
            g.tap(key);
            g.frames(3);
            assert!(g.page() == Page::Board && g.pointer_free() && g.sees(title) && g.sees(line), "{title}");
            g.tap(key);
            g.frames(2);
            assert!(g.page() == Page::Closed && !g.pointer_free() && !g.sees("Close  [Esc]"));
        }
        g.tap(KeyCode::KeyB);
        g.tap(KeyCode::KeyM);
        g.frames(3);
        assert!(g.sees("MISSIONS") && g.page() == Page::Board, "one key further");
        g.click("Tutorials");
        g.frames(3);
        assert!(g.sees("TUTORIALS") && g.sees("LEGACY CORE TECH") && g.sees("Timed roll"));
        // Words of a lesson name the key somebody has.
        g.click("Slide");
        g.frames(3);
        assert!(g.sees("Hold [Shift] at a run"));
        g.tap(KeyCode::Escape);
        assert_eq!(g.page(), Page::Closed);
        // And the pause menu leads there.
        for (line, title) in [("Time trials", "TIME TRIALS"), ("Missions", "MISSIONS"), ("Races", "RACES"), ("Tutorials", "TUTORIALS")] {
            g.tap(KeyCode::Escape);
            g.frames(3);
            g.click(line);
            g.frames(3);
            assert!(g.page() == Page::Board && g.sees(title), "{line}");
            g.tap(KeyCode::Escape);
            assert_eq!(g.page(), Page::Closed);
        }
    }

    #[test]
    fn every_page_of_the_board_fits() {
        for size in [UVec2::new(1280, 720), UVec2::new(1600, 900), UVec2::new(1920, 1200), UVec2::new(3440, 1440)] {
            let mut g = Game::sized(size);
            g.tap(KeyCode::KeyB);
            for tab in Tab::ALL {
                let n = match tab {
                    Tab::Trials => 15,
                    Tab::Missions => 15,
                    Tab::Races => 6,
                    Tab::Lessons => 18,
                };
                for i in [0, n / 2, n - 1] {
                    g.app.world_mut().resource_mut::<Board>().turn_to(tab);
                    g.frames(3);
                    press(&mut g, Press::Row(i));
                    g.frames(3);
                    let lines: Vec<(String, Rect)> = g.texts().into_iter().map(|t| (t.1, t.2)).collect();
                    assert!(lines.len() > 30, "{tab:?}");
                    let (w, h) = (size.x as f32, size.y as f32);
                    for (k, (t, r)) in lines.iter().enumerate() {
                        assert!(r.min.x > 0.0 && r.max.x < w && r.min.y > 0.0 && r.max.y < h, "\"{t}\" at {size} on {tab:?} {i}: {r:?}");
                        for (u, q) in &lines[k + 1..] {
                            let o = r.intersect(*q).size();
                            assert!(o.x <= 1.0 || o.y <= 3.0, "\"{t}\" covers \"{u}\" at {size} on {tab:?} {i}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_trial_from_the_board_lends_what_it_needs_and_gives_it_back() {
        let mut g = Game::playing();
        g.app.world_mut().resource_mut::<Profile>().data.sandbox = true;
        g.app.world_mut().resource_mut::<Profile>().data.loadout.left = LeftGear::Pulse;
        g.frames(3);
        g.tap(KeyCode::KeyB);
        g.frames(3);
        g.click("Beginner Rooftop Sprint");
        g.frames(2);
        assert!(g.sees("Run it gearless") && g.sees("BRONZE") && g.sees("MASTER"));
        press(&mut g, Press::Go(false));
        g.frames(4);
        assert_eq!((g.page(), contest(&g).now), (Page::Closed, Now::Trial(0, false)));
        assert_eq!(g.player().loadout.left, LeftGear::None, "gear stays at home");
        assert_eq!(g.app.world().resource::<Profile>().data.loadout.left, LeftGear::Pulse, "but nobody has lost it");
        assert!(g.sees("The clock starts as you leave the ring"));
        // With gear, and F4 for another go.
        g.tap(KeyCode::KeyB);
        g.frames(3);
        press(&mut g, Press::Division(true));
        press(&mut g, Press::Go(true));
        g.frames(4);
        assert!(contest(&g).now == Now::Trial(0, true) && g.player().loadout.left == LeftGear::Pulse);
        let start = g.player().sim.pos;
        be_at(&mut g, start + Vec3::X * 7.0);
        g.tap(KeyCode::F4);
        g.frames(4);
        assert!(g.player().sim.pos.distance(start) < 0.6 && contest(&g).now == Now::Trial(0, true));
        // Off somewhere else, it is over, and one's own things are back.
        be_at(&mut g, start + Vec3::X * 70.0);
        g.frames(150);
        assert!(contest(&g).now == Now::Free && g.player().lent.is_none());
    }

    #[test]
    fn rings_time_a_run_splits_show_and_medals_are_won() {
        let mut g = Game::playing();
        g.frames(5);
        let (gates, par) = {
            let c = &g.app.world().resource::<CityRes>().city;
            (c.courses[0].gates.clone(), contest(&g).paces.courses[0].as_ref().unwrap().ms)
        };
        g.app.world_mut().resource_mut::<Contest>().now = Now::Trial(0, false);
        // From ring to ring, as fast as the medal for silver asks.
        be_at(&mut g, gates[0]);
        g.frames(2);
        let pace = par as f32 * 1.2 / 1000.0 / (gates.len() - 1) as f32;
        for (k, gate) in gates.iter().enumerate().skip(1) {
            let until = (pace * 60.0) as usize;
            // Held in the air between two rings, out of reach of both.
            let wait = gates[k - 1].lerp(*gate, 0.5) + Vec3::Y * 30.0;
            for _ in 0..until {
                be_at(&mut g, wait);
                g.app.world_mut().resource_mut::<Player>().sim.health = 100.0;
                g.frames(1);
            }
            be_at(&mut g, *gate + Vec3::Y * 0.6);
            g.frames(1);
            if k == 2 {
                assert!(g.sees("SPLITS") && g.sees("Ring 2") && g.sees("ring 3/6") && g.sees("GEARLESS"));
            }
        }
        g.frames(2);
        assert!(g.sees("SILVER") && g.sees("First time on record") && g.sees("Again"), "{:?}", g.texts().iter().map(|t| t.1.clone()).collect::<Vec<_>>());
        let seed = shared::DEFAULT_SEED;
        let p = &g.app.world().resource::<Profile>().data;
        assert_eq!(p.medal(&shared::progress::trial_key(seed, "Beginner Rooftop Sprint", false)), Some(Medal::Silver));
        assert!(p.xp > 0);
        // The other division knows nothing of it.
        let t = g.app.world().resource::<Trials>();
        assert!(t.best[0][0].ms > 0 && t.best[0][1].ms == 0);
        // And next time there is somebody to run against: oneself, and the pace of gold.
        g.app.world_mut().resource_mut::<Contest>().verdict = None;
        be_at(&mut g, gates[0]);
        g.frames(2);
        be_at(&mut g, gates[0].lerp(gates[1], 0.4) + Vec3::Y * 12.0);
        g.frames(12);
        let on = &g.app.world().resource::<crate::trials::Ghosts>().on;
        assert!(on[0].as_ref().is_some_and(|o| o.2 == "Your best") && on[1].as_ref().is_some_and(|o| o.2 == "Gold pace"));
        g.app.world_mut().resource_mut::<Settings>().gameplay.best_ghost = false;
        g.app.world_mut().resource_mut::<Settings>().gameplay.pacer = crate::settings::Pacer::Off;
        g.frames(3);
        assert!(g.app.world().resource::<crate::trials::Ghosts>().on.iter().all(Option::is_none));
    }

    #[test]
    fn a_mission_counts_down_and_ends_one_way_or_the_other() {
        let mut g = Game::playing();
        g.frames(5);
        g.tap(KeyCode::KeyM);
        g.frames(3);
        g.click("Plaza Parcel");
        g.frames(2);
        assert!(g.sees("Pick up the parcel") && g.sees("Start mission"));
        press(&mut g, Press::Go(false));
        g.frames(4);
        let Now::Mission(m) = contest(&g).now else { panic!("{:?}", contest(&g).now) };
        let mission = g.app.world().resource::<CityRes>().city.missions[m].clone();
        assert!(g.player().sim.pos.distance(mission.start) < 1.0 && g.sees("1/2   Pick up the parcel"));
        let spots: Vec<Vec3> = mission.tasks.iter().filter_map(|t| if let shared::missions::Task::Reach(at, _) = t { Some(*at) } else { None }).collect();
        be_at(&mut g, mission.start + Vec3::X * 4.0);
        g.frames(2);
        be_at(&mut g, spots[0]);
        g.frames(2);
        assert!(g.sees("2/2   Deliver it"));
        be_at(&mut g, spots[1]);
        g.frames(3);
        assert!(g.sees("MASTER") && g.sees("left on the clock"));
        assert_eq!(g.app.world().resource::<Profile>().data.medal(&shared::progress::mission_key(shared::DEFAULT_SEED, "Plaza Parcel")), Some(Medal::Master));
        // Again at once, and this time it goes wrong.
        g.tap(KeyCode::F4);
        g.frames(4);
        assert!(contest(&g).verdict.is_none() && g.player().sim.pos.distance(mission.start) < 1.0);
        be_at(&mut g, mission.start + Vec3::X * 4.0);
        g.frames(2);
        g.app.world_mut().resource_mut::<Jobs>().limit = 0.2;
        g.frames(20);
        assert!(g.sees("OUT OF TIME") && g.sees("Once more?"));
    }

    #[test]
    fn a_lesson_waits_for_the_technique_and_moves_on() {
        let mut g = Game::playing();
        g.frames(5);
        g.app.world_mut().resource_mut::<Settings>().binds.set(Action::UpMovement, 0, crate::binds::Bind::Key(KeyCode::KeyK));
        g.tap(KeyCode::KeyB);
        g.frames(2);
        g.click("Tutorials");
        g.frames(3);
        g.click("Edge jump");
        g.frames(3);
        press(&mut g, Press::Go(false));
        g.frames(4);
        assert_eq!(contest(&g).now, Now::Lesson(0, 1));
        assert!(g.sees("Edge jump") && g.sees("BASICS   2 of 6") && g.sees("[K]"), "{:?}", g.texts().iter().map(|t| t.1.clone()).collect::<Vec<_>>());
        let lessons = g.app.world().resource::<CityRes>().city.stages[0].lessons.clone();
        // The ring alone is not enough.
        be_at(&mut g, lessons[1].ring);
        g.frames(3);
        assert_eq!(contest(&g).now, Now::Lesson(0, 1));
        // The technique is seen, and then the ring counts.
        be_at(&mut g, lessons[1].ring + Vec3::Y * 9.0);
        g.app.world_mut().resource_mut::<School>().pupil.update(&lessons[1], Vec3::ZERO, Vec3::ZERO, &[MoveEvent::Trick(Trick::EdgeJump)]);
        g.frames(2);
        assert!(g.sees("That is it. Now through the ring"));
        be_at(&mut g, lessons[1].ring);
        g.frames(3);
        assert_eq!(contest(&g).now, Now::Lesson(0, 2));
        assert!(g.sees("Monkey vault") && g.app.world().resource::<Profile>().data.medals.contains_key("lesson/Basics/Edge jump"));
        // A fall leads back to where this lesson begins.
        assert!(g.player().sim.safe_pos.distance(lessons[2].start) < 0.1 && g.player().sim.lock_safe);
        // The last one ends the stage, and one's own things are back.
        g.app.world_mut().resource_mut::<School>().at = Some((0, 5));
        g.app.world_mut().resource_mut::<School>().pupil.did = true;
        be_at(&mut g, lessons[5].ring);
        g.frames(3);
        assert!(g.sees("STAGE COMPLETE") && contest(&g).now == Now::Free && g.player().lent.is_none());
    }

    #[test]
    fn hidden_means_hidden_for_all_of_this_too() {
        let mut g = Game::playing();
        g.frames(5);
        g.app.world_mut().resource_mut::<Contest>().now = Now::Lesson(0, 0);
        g.app.world_mut().resource_mut::<School>().at = Some((0, 0));
        g.frames(4);
        assert!(g.sees("BASICS   1 of 6"));
        g.tap(KeyCode::F10);
        g.frames(5);
        assert!(g.texts().is_empty(), "{:?}", g.texts().iter().map(|t| t.1.clone()).collect::<Vec<_>>());
    }

    #[test]
    fn loading_a_saved_position_cancels_an_active_trial() {
        let mut g = Game::playing();
        g.frames(10);
        let save_pos = {
            let mut p = g.app.world_mut().resource_mut::<Player>();
            p.sim.grounded = true;
            p.sim.grounded_time = 0.65;
            p.sim.pos
        };
        g.tap(KeyCode::KeyK);
        g.frames(2);
        let key = {
            let city = &g.app.world().resource::<CityRes>().city;
            shared::progress::saved_key(city.mode, city.seed)
        };
        assert!(g.app.world().resource::<Profile>().data.saved_positions.get(&key).and_then(|s| s.get(0)).is_some());

        // Start a Time Trial, then load slot 1 -> active trial is strictly cancelled!
        g.app.world_mut().resource_mut::<Contest>().now = Now::Trial(0, false);
        g.app.world_mut().resource_mut::<Trials>().active = Some(0);
        g.tap(KeyCode::KeyL);
        g.frames(3);
        assert_eq!(contest(&g).now, Now::Free);
        assert_eq!(g.app.world().resource::<Trials>().active, None);
        assert!(g.player().sim.pos.distance(save_pos) < 0.2);
    }
}
