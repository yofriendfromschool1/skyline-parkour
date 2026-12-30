//! The connection to a server, embedded or remote, and the players on it.

use crate::args::{Args, Launch, with_port};
use crate::binds::Action;
use crate::settings::Settings;
use crate::city_view::{CityMaterials, CityPart, CityRes, spawn_city};
use crate::player::{MainCamera, Player};
use crate::room::Room;
use crate::rig::{self, Drive, RigInput, RigMeshes, Skin};
use bevy::asset::RenderAssetUsages;
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use server::{Config, Hosted};
use shared::city::{City, District};
use shared::interp::Track;
use shared::loadout::Outfit;
use shared::movement::{MoveState, VAULT_POSE, VaultMode};
use shared::net::{NetClient, NetEvent, Weather};
use shared::protocol::{BoardEntry, PlayerId, PlayerState, RaceState};
use std::collections::{HashMap, VecDeque};
use std::time::Duration;

#[derive(States, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Screen {
    #[default]
    Menu,
    Playing,
}

pub struct Remote {
    pub name: String,
    pub color: u8,
    pub rank_tier: u8,
    pub track: Track,
    pub shown: Option<PlayerState>,
    root: Entity,
    ribbon: Entity,
    rope: Entity,
    trail: VecDeque<Vec3>,
    state: MoveState,
    since: f32,
    /// Since they last put their hands on an obstacle.
    vaulted: f32,
    pub outfit: Outfit,
    /// Time since it was last thrown off a wall by a rail, and which way round.
    pub spin: (f32, f32),
    /// Their spring pads, and their cables.
    pub springs: Vec<Vec3>,
    pub lines: Vec<shared::world::Zipline>,
}

impl Remote {
    /// The same as [`shared::movement::PlayerSim::vault_pose`], from what is sent.
    fn vault_pose(&self, state: MoveState) -> Option<(VaultMode, f32)> {
        let on = state == MoveState::Vault || (matches!(state, MoveState::Air | MoveState::Run) && self.vaulted < VAULT_POSE);
        on.then_some((if self.outfit.active.speeding { VaultMode::Speed } else { VaultMode::Monkey }, self.vaulted))
    }
}

/// Lines for the chat box: text, colour, age in seconds.
#[derive(Clone)]
pub struct Line {
    pub text: String,
    pub color: Color,
    pub age: f32,
}

#[derive(Resource, Default)]
pub struct Session {
    pub net: Option<NetClient>,
    hosted: Option<Hosted>,
    pub remotes: HashMap<PlayerId, Remote>,
    pub color: u8,
    pub feed: Vec<Line>,
    /// By course, and whether with gear.
    pub boards: HashMap<(u8, bool), Vec<BoardEntry>>,
    /// Every race anybody has a place in.
    pub races: HashMap<u8, RaceState>,
    /// Live multiplayer Tag / Hide & Seek / Ranked snapshot from server.
    pub mode_snapshot: Option<shared::modes::ModeSnapshot>,
    /// What others have done to doors, and how long ago.
    pub doors: Vec<(usize, shared::movement::DoorAct, f32)>,
    /// Shown on the menu after a failed or lost connection.
    pub problem: Option<String>,
    pub label: String,
    send_timer: f32,
    retry: f32,
    remote_address: Option<String>,
}

pub const NOTICE: Color = Color::srgb(1.0, 0.78, 0.30);

impl Session {
    pub fn say(&mut self, text: impl Into<String>, color: Color) {
        self.feed.push(Line { text: text.into(), color, age: 0.0 });
        if self.feed.len() > 40 {
            self.feed.remove(0);
        }
    }

    pub fn name_of(&self, id: PlayerId) -> String {
        self.remotes.get(&id).map_or_else(|| "Somebody".into(), |r| r.name.clone())
    }

    /// Start a session. Solo and hosted games run the same server in-process.
    pub fn open(&mut self, launch: Launch, args: &Args, settings: &Settings) {
        self.problem = None;
        self.net = None;
        self.hosted = None;
        self.boards.clear();
        self.races.clear();
        self.doors.clear();
        self.remote_address = None;
        let mode = args.mode.unwrap_or(settings.gameplay.mode);
        let cfg = Config {
            seed: args.seed.unwrap_or(shared::DEFAULT_SEED),
            mode,
            board: Some(crate::args::save_dir().join("leaderboard.tsv")),
            quiet: true,
            sky: crate::room::first(args, settings),
            clock: args.clock.unwrap_or(0.0),
            ..default()
        };
        let target = match launch {
            Launch::Menu => return,
            Launch::Solo | Launch::Host => {
                let bind = if launch == Launch::Host { format!("0.0.0.0:{}", shared::DEFAULT_PORT) } else { "127.0.0.1:0".into() };
                let _ = std::fs::create_dir_all(crate::args::save_dir());
                match Hosted::start(bind.as_str(), cfg) {
                    Ok(h) => {
                        let port = h.addr.port();
                        self.hosted = Some(h);
                        self.label = if launch == Launch::Host { format!("Hosting on UDP {port}") } else { "Solo".into() };
                        format!("127.0.0.1:{port}")
                    }
                    Err(e) => {
                        self.problem = Some(format!("Could not host: {e}"));
                        return;
                    }
                }
            }
            Launch::Join => {
                let a = with_port(if args.connect.is_empty() { &settings.player.server } else { &args.connect });
                self.label = a.clone();
                self.remote_address = Some(a.clone());
                a
            }
        };
        self.dial(&target, args, settings);
    }

    fn dial(&mut self, target: &str, args: &Args, settings: &Settings) {
        let name = args.name.as_deref().unwrap_or(&settings.player.name);
        match NetClient::connect(target, name) {
            Ok(n) => {
                let delay = Duration::from_millis(args.lag);
                self.net = Some(n.with_weather(Weather { delay, jitter: delay / 5, loss: if args.lag > 0 { 0.01 } else { 0.0 } }));
            }
            Err(e) => self.problem = Some(format!("Cannot reach {target}: {e}")),
        }
    }

    pub fn close(&mut self) {
        self.net = None;
        self.hosted = None;
        self.feed.clear();
    }
}

#[derive(Resource)]
pub struct RemoteAssets {
    ribbon: Handle<StandardMaterial>,
    rope: Handle<StandardMaterial>,
    rope_mesh: Handle<Mesh>,
    sheath: Handle<StandardMaterial>,
    sheath_mesh: Handle<Mesh>,
}

impl RemoteAssets {
    /// For strips made by [`fill_ribbon`].
    pub fn ribbon_material(&self) -> Handle<StandardMaterial> {
        self.ribbon.clone()
    }

    /// A taut line: a thin bright core in a soft sheath of light, one metre long.
    pub fn spawn_rope(&self, commands: &mut Commands) -> Entity {
        commands
            .spawn((Mesh3d(self.rope_mesh.clone()), MeshMaterial3d(self.rope.clone()), Transform::default(), Visibility::Hidden, NotShadowCaster))
            .with_child((Mesh3d(self.sheath_mesh.clone()), MeshMaterial3d(self.sheath.clone()), Transform::default(), NotShadowCaster))
            .id()
    }
}

pub fn setup(mut commands: Commands, mut mats: ResMut<Assets<StandardMaterial>>, mut meshes: ResMut<Assets<Mesh>>) {
    commands.insert_resource(RemoteAssets {
        ribbon: mats.add(StandardMaterial {
            base_color: Color::WHITE,
            unlit: true,
            alpha_mode: AlphaMode::Add,
            cull_mode: None,
            fog_enabled: false,
            ..default()
        }),
        rope: mats.add(StandardMaterial {
            base_color: Color::srgb(0.1, 0.9, 1.0),
            emissive: LinearRgba::rgb(0.05, 0.8, 1.0) * 6.0,
            ..default()
        }),
        rope_mesh: meshes.add(Cylinder::new(0.011, 1.0).mesh().resolution(8)),
        sheath: mats.add(StandardMaterial {
            base_color: Color::srgba(0.10, 0.75, 1.0, 0.22),
            unlit: true,
            alpha_mode: AlphaMode::Add,
            fog_enabled: false,
            ..default()
        }),
        sheath_mesh: meshes.add(Cylinder::new(0.040, 1.0).mesh().resolution(10).without_caps()),
    });
}

/// Pump the socket and turn network events into world changes.
#[allow(clippy::too_many_arguments)]
pub fn receive(
    mut commands: Commands,
    mut session: ResMut<Session>,
    mut player: ResMut<Player>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    city_mats: Res<CityMaterials>,
    rig_meshes: Res<RigMeshes>,
    assets: Res<RemoteAssets>,
    mut city: ResMut<CityRes>,
    parts: Query<Entity, With<CityPart>>,
    mut next: ResMut<NextState<Screen>>,
    time: Res<Time>,
    (args, mut room): (Res<Args>, ResMut<Room>),
    settings: Res<Settings>,
) {
    let s = &mut *session;
    for l in &mut s.feed {
        l.age += time.delta_secs();
    }
    let Some(net) = &mut s.net else {
        // A lost remote game keeps running locally while we try again.
        if let Some(addr) = s.remote_address.clone() {
            s.retry -= time.delta_secs();
            if s.retry <= 0.0 {
                s.retry = 10.0;
                s.dial(&addr, &args, &settings);
            }
        }
        return;
    };
    let now = time.elapsed_secs_f64();
    let (events, me) = (net.poll(), net.id);
    let clock = net.world_clock();
    for ev in events {
        match ev {
            NetEvent::Connected { seed, mode, color, .. } => {
                let again = s.problem.take().is_some();
                s.color = color;
                if seed != city.city.seed || mode != city.city.mode {
                    for e in &parts {
                        commands.entity(e).try_despawn();
                    }
                    city.replace(City::generate_mode(seed, mode));
                    spawn_city(&mut commands, &mut meshes, &city_mats, &city.city, settings.gameplay.disable_props);
                }
                player.sim.mode = mode;
                if !again {
                    let sp = city.city.spawn(District::Starter);
                    player.teleport(sp.pos, sp.yaw);
                    s.feed.clear();
                }
                next.set(Screen::Playing);
                let label = s.label.clone();
                s.say(format!("Connected: {label} [{}]", mode.label()), NOTICE);
                let b = &settings.binds;
                s.say(
                    format!("{} to chat, {} for tools, Escape for the menu", b.short(Action::Chat), b.short(Action::DebugOverlay)),
                    Color::srgb(0.8, 0.85, 0.9),
                );
            }
            NetEvent::Rejected(why) => {
                s.problem = Some(why);
                s.net = None;
                s.remote_address = None;
                break;
            }
            NetEvent::Lost => {
                s.problem = Some("No answer from the server".into());
                s.net = None;
                s.retry = 2.0;
                for (_, r) in s.remotes.drain() {
                    for e in [r.root, r.ribbon, r.rope] {
                        commands.entity(e).try_despawn();
                    }
                }
                s.say("Connection lost - still running locally, retrying", NOTICE);
                break;
            }
            NetEvent::Joined { id, name, color } => {
                if id == me {
                    continue;
                }
                let c = rig::accent(color);
                s.feed.push(Line { text: format!("{name} joined"), color: Color::LinearRgba(c), age: 0.0 });
                let root = rig::spawn(&mut commands, &rig_meshes, &mut mats, Skin::Solid(c));
                commands.entity(root).try_insert((Visibility::Hidden, rig::Dress::default()));
                let ribbon = commands
                    .spawn((
                        Mesh3d(meshes.add(empty_ribbon())),
                        MeshMaterial3d(assets.ribbon.clone()),
                        Transform::IDENTITY,
                        Visibility::Hidden,
                        NotShadowCaster,
                        bevy::camera::visibility::NoCpuCulling,
                    ))
                    .id();
                let rope = assets.spawn_rope(&mut commands);
                let r = Remote {
                    name,
                    color,
                    rank_tier: 0,
                    track: Track::default(),
                    shown: None,
                    root,
                    ribbon,
                    rope,
                    trail: VecDeque::new(),
                    state: MoveState::Idle,
                    since: 0.0,
                    vaulted: 9.0,
                    spin: (10.0, 1.0),
                    springs: Vec::new(),
                    lines: Vec::new(),
                    outfit: Outfit::default(),
                };
                if let Some(old) = s.remotes.insert(id, r) {
                    for e in [old.root, old.ribbon, old.rope] {
                        commands.entity(e).try_despawn();
                    }
                }
            }
            NetEvent::Left { id, name } => {
                if let Some(r) = s.remotes.remove(&id) {
                    for e in [r.root, r.ribbon, r.rope] {
                        commands.entity(e).try_despawn();
                    }
                    s.feed.push(Line { text: format!("{name} left"), color: Color::srgb(0.65, 0.7, 0.75), age: 0.0 });
                }
            }
            NetEvent::State { id, time, state } => {
                if let Some(r) = s.remotes.get_mut(&id) {
                    r.track.push(time, now, state);
                }
            }
            NetEvent::Chat { from, name, text } => {
                let c = if from == me { s.color } else { s.remotes.get(&from).map_or(9, |r| r.color) };
                s.feed.push(Line { text: format!("{name}: {text}"), color: Color::LinearRgba(rig::accent(c)).mix(&Color::WHITE, 0.45), age: 0.0 });
            }
            NetEvent::Notice(t) => s.feed.push(Line { text: t, color: NOTICE, age: 0.0 }),
            NetEvent::Springs { owner, at } => {
                if let Some(r) = s.remotes.get_mut(&owner) {
                    r.springs = at;
                }
            }
            NetEvent::Lines { owner, at } => {
                if let Some(r) = s.remotes.get_mut(&owner) {
                    r.lines = at.into_iter().map(|(a, b)| shared::world::Zipline { a, b }).collect();
                }
            }
            NetEvent::Door { index, act, ago } => s.doors.push((index, act, ago)),
            NetEvent::Climate(c) => {
                room.clock = clock;
                crate::room::hear(&mut room, c);
            }
            NetEvent::Board { course, geared, top } => {
                s.boards.insert((course, geared), top);
            }
            NetEvent::Race(r) => {
                s.races.insert(r.race, r);
            }
            NetEvent::Mode(m) => {
                s.mode_snapshot = if m.kind == shared::modes::SnapKind::None { None } else { Some(m) };
            }
            NetEvent::Rank { id, tier } => {
                if let Some(r) = s.remotes.get_mut(&id) {
                    r.rank_tier = tier;
                }
            }
        }
    }
}

/// Send our own state at 60 Hz.
pub fn send(mut session: ResMut<Session>, player: Res<Player>, screen: Res<State<Screen>>, time: Res<Time>) {
    session.send_timer += time.delta_secs();
    if session.send_timer < 1.0 / 60.0 {
        return;
    }
    session.send_timer = (session.send_timer - 1.0 / 60.0).min(1.0 / 60.0);
    let state = (*screen.get() == Screen::Playing).then(|| player.net_state());
    if let Some(net) = &mut session.net {
        net.send(state);
    }
}

/// Play back every remote player through their jitter buffer.
pub fn present(
    mut commands: Commands,
    (mut sparks, mut shows): (MessageWriter<crate::fx::SparkAt>, MessageWriter<crate::kit_fx::Show>),
    mut session: ResMut<Session>,
    mut rigs: Query<(&mut Transform, &mut Visibility, &mut Drive), Without<MainCamera>>,
    mut others: Query<(&mut Transform, &mut Visibility), (Without<Drive>, Without<MainCamera>)>,
    ribbons: Query<&Mesh3d>,
    mut meshes: ResMut<Assets<Mesh>>,
    camera: Query<&Transform, With<MainCamera>>,
    time: Res<Time>,
) {
    let dt = time.delta_secs();
    let eye = camera.single().map_or(Vec3::ZERO, |c| c.translation);
    for r in session.remotes.values_mut() {
        let last = r.shown;
        r.shown = r.track.advance(dt as f64);
        let Some(st) = r.shown else { continue };
        if st.state != r.state {
            r.state = st.state;
            r.since = 0.0;
            if st.state == MoveState::Vault {
                r.vaulted = 0.0;
            }
        }
        r.since += dt;
        r.vaulted += dt;
        r.spin.0 += dt;
        // New clothes, or a mag discharge?
        let o = Outfit::unpack(st.outfit);
        if o != r.outfit {
            if o.loadout != r.outfit.loadout {
                commands.entity(r.root).try_insert(rig::Dress { loadout: o.loadout, level: o.level as u32, reborn: None });
            }
            // Whatever they just did with their gear, seen from outside.
            let (a, b, l) = (o.active, r.outfit.active, o.loadout);
            let mid = st.pos + Vec3::Y;
            let ahead = shared::movement::look_dir(st.yaw, st.pitch);
            let glow = shared::loadout::skin(l.left_skin).glow;
            let along = st.vel.normalize_or(Vec3::Y);
            use crate::kit_fx::{Kind, PHASE};
            use shared::loadout::{BackGear, Glove, HipGear, LeftGear, LegGear};
            let mut show = |kind, at, dir, color| {
                shows.write(crate::kit_fx::Show { kind, at, dir, color });
            };
            if a.left != b.left {
                match l.left {
                    LeftGear::MagRail => {
                        sparks.write(crate::fx::SparkAt { pos: st.pos + Vec3::Y * 1.1, color: glow });
                        // Thrown off a wall: turn away from it, which is the way it flies.
                        let right = Vec3::new(st.yaw.cos(), 0.0, -st.yaw.sin());
                        r.spin = (0.0, if st.vel.dot(right) < 0.0 { 1.0 } else { -1.0 });
                        show(Kind::Mag, mid, along, glow);
                    }
                    LeftGear::Pulse => show(Kind::Pulse, mid + ahead * 0.9, ahead, [0.75, 0.92, 1.0]),
                    LeftGear::Redirector => show(Kind::Pierce, mid, along, glow),
                    _ => {}
                }
            }
            if a.back != b.back {
                match l.back {
                    BackGear::Resetter => show(Kind::Reset, mid, Vec3::Y, [0.05, 0.85, 1.0]),
                    BackGear::Sword if st.state == MoveState::Phase => show(Kind::Blink, st.pos, along * 3.0, PHASE),
                    BackGear::Sword => show(Kind::Parry, st.pos, Vec3::Y, PHASE),
                    BackGear::Uncapper => show(Kind::Burst, mid, Vec3::Y, [1.0, 0.45, 0.10]),
                    BackGear::RocketLauncher => show(Kind::Burst, st.pos, Vec3::Y, [1.0, 0.50, 0.12]),
                    _ => {}
                }
            }
            if a.leg != b.leg {
                match l.leg {
                    LegGear::Thrusters => show(Kind::Jets, st.pos, Vec3::NEG_Y, [1.0, 0.55, 0.15]),
                    LegGear::Phase => {
                        let from = last.map_or(st.pos, |l| l.pos);
                        show(Kind::Blink, from, st.pos - from, PHASE);
                    }
                    _ => {}
                }
            }
            if a.hip != b.hip && l.hip == HipGear::CyberLeg {
                show(Kind::Upshift, st.pos, Vec3::Y, [1.0, 0.45, 0.10]);
            }
            if a.hip != b.hip && l.hip == HipGear::Can && st.state.is_air() {
                show(Kind::Can, st.pos + Vec3::Y * 0.9, ahead, [0.10, 0.75, 0.30]);
            }
            if a.right != b.right && l.glove == Glove::VaultHook {
                show(Kind::Spring, st.pos, along, [0.85, 0.90, 1.0]);
            }
            r.outfit = o;
        }
        let warped = last.is_none_or(|l| l.warp != st.warp || l.pos.distance(st.pos) > 12.0);
        if let Ok((mut tf, mut vis, mut drive)) = rigs.get_mut(r.root) {
            tf.translation = st.pos;
            *vis = Visibility::Inherited;
            drive.0 = RigInput { state: st.state, vel: st.vel, yaw: st.yaw, pitch: st.pitch, since: r.since, spin: shared::movement::mag_spin(r.spin.0) * r.spin.1, riding: r.outfit.active.gliding && r.outfit.loadout.back == shared::loadout::BackGear::Deck, vault: r.vault_pose(st.state), show: 0.0 };
        }
        if let Ok((mut tf, mut vis)) = others.get_mut(r.rope) {
            *vis = place_rope(&mut tf, st.pos + Vec3::Y * 1.75, st.hook);
        }

        // Speed ribbon at high combo.
        if warped {
            r.trail.clear();
        }
        let hot = st.tier >= 1 && st.vel.length() > 7.0;
        if hot {
            r.trail.push_front(st.pos + Vec3::Y * 1.05);
        } else {
            r.trail.pop_back();
        }
        r.trail.truncate(70);
        if let Ok((_, mut vis)) = others.get_mut(r.ribbon) {
            *vis = if r.trail.len() > 3 { Visibility::Inherited } else { Visibility::Hidden };
        }
        if r.trail.len() > 3
            && let Ok(m) = ribbons.get(r.ribbon)
            && let Some(mut mesh) = meshes.get_mut(&m.0)
        {
            let c = rig::accent(r.color);
            fill_ribbon(&mut mesh, r.trail.make_contiguous(), eye, c, 0.10 + 0.05 * st.tier as f32);
        }
    }
}

/// Stretch a unit cylinder between a hand and a hook.
pub fn place_rope(tf: &mut Transform, hand: Vec3, hook: Option<Vec3>) -> Visibility {
    let Some(h) = hook else { return Visibility::Hidden };
    let d = h - hand;
    if d.length() < 0.05 {
        return Visibility::Hidden;
    }
    tf.translation = (hand + h) * 0.5;
    tf.rotation = Quat::from_rotation_arc(Vec3::Y, d.normalize());
    tf.scale = Vec3::new(1.0, d.length(), 1.0);
    Visibility::Inherited
}

pub fn empty_ribbon() -> Mesh {
    let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    fill_ribbon(&mut m, &[Vec3::ZERO; 4], Vec3::Y, LinearRgba::BLACK, 0.0);
    m
}

/// Camera-facing strip along `points`, fading toward the tail.
pub fn fill_ribbon(mesh: &mut Mesh, points: &[Vec3], eye: Vec3, c: LinearRgba, width: f32) {
    let n = points.len();
    let (mut pos, mut col, mut idx) = (Vec::with_capacity(n * 2), Vec::with_capacity(n * 2), Vec::with_capacity(n * 6));
    for i in 0..n {
        let along = points[(i + 1).min(n - 1)] - points[i.saturating_sub(1)];
        let side = along.cross(eye - points[i]).normalize_or(Vec3::Y) * width * (1.0 - i as f32 / n as f32);
        let k = (1.0 - i as f32 / n as f32).powi(2) * (i as f32 / 4.0).min(1.0) * 0.55;
        for s in [side, -side] {
            pos.push((points[i] + s).to_array());
            col.push([c.red * k, c.green * k, c.blue * k, 1.0]);
        }
        if i + 1 < n {
            let b = i as u32 * 2;
            idx.extend([b, b + 1, b + 2, b + 1, b + 3, b + 2]);
        }
    }
    let count = pos.len();
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; count]);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, col);
    mesh.insert_indices(Indices::U32(idx));
}

/// Drop everyone when returning to the menu.
pub fn leave(mut commands: Commands, mut session: ResMut<Session>) {
    for (_, r) in session.remotes.drain() {
        for e in [r.root, r.ribbon, r.rope] {
            commands.entity(e).try_despawn();
        }
    }
    session.remote_address = None;
    session.close();
}

/// Live city rebuild when toggling Legacy <-> Reborn on the Main Menu or during `--soak`.
pub fn sync_city_mode(
    mut commands: Commands,
    screen: Res<State<Screen>>,
    args: Res<Args>,
    settings: Res<Settings>,
    mut city: ResMut<CityRes>,
    mut player: ResMut<Player>,
    mut meshes: ResMut<Assets<Mesh>>,
    city_mats: Res<CityMaterials>,
    parts: Query<Entity, With<CityPart>>,
) {
    let allow = *screen.get() == Screen::Menu || args.soak.is_some();
    if !allow || settings.gameplay.mode == city.city.mode {
        return;
    }
    let want = settings.gameplay.mode;
    let seed = city.city.seed;
    let is_lava = city.city.is_lava_map;
    for e in &parts {
        commands.entity(e).try_despawn();
    }
    city.replace(if is_lava { City::generate_lava(seed, want) } else { City::generate_mode(seed, want) });
    spawn_city(&mut commands, &mut meshes, &city_mats, &city.city, settings.gameplay.disable_props);
    player.sim.mode = want;
    let sp = city.city.spawn(District::Starter);
    player.teleport(sp.pos, sp.yaw);
}
