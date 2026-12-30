//! F1 overlay: performance, network, position, live tuning and teleports. Also
//! the automation used for screenshots and benchmarks.

use crate::args::Args;
use crate::binds::{Action, Bind};
use crate::curtain::Curtain;
use crate::hud::{ChatBox, HudRoot, Tips, text};
use crate::menu::{Menu, Page};
use crate::player::{Focus, Player};
use crate::session::Screen;
use crate::settings::{Latency, Lighting, Preset, Settings, Sync};
use crate::board::{Board, Tab};
use crate::contest::{Now, Stage};
use bevy::diagnostic::{DiagnosticsStore, EntityCountDiagnosticsPlugin, FrameTimeDiagnosticsPlugin};
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use shared::bot::Bot;
use shared::city::{District, Kit};
use shared::world::CollisionWorld;
use shared::loadout::{BackGear, Glove, HipGear, Item, LeftGear, LegGear, Loadout};
use shared::movement::{Tuning, VaultMode};

#[derive(Resource, Default)]
pub struct Overlay {
    pub open: bool,
    pub towers_open: bool,
    tower_pick: usize,
    pick: usize,
    timer: f32,
}

/// Which `--view` is on screen.
#[derive(Resource, Default)]
pub struct ShotIndex(pub usize);

#[derive(Component)]
pub struct Panel;

#[derive(Component)]
pub struct PanelText;

type Field = (&'static str, f32, fn(&mut Tuning) -> &mut f32);

/// The handful of numbers worth playing with live: name, step, accessor.
const FIELDS: [Field; 20] = [
    ("air_control", 2.0, |t| &mut t.air_control),
    ("air_strafe_turn", 0.25, |t| &mut t.air_strafe_turn),
    ("air speed from strafing", 0.5, |t| &mut t.air_speed),
    ("run speed", 0.2, |t| &mut t.run_speed),
    ("jump velocity", 0.2, |t| &mut t.jump_vy),
    ("gravity up", 0.5, |t| &mut t.gravity_up),
    ("gravity down", 0.5, |t| &mut t.gravity_down),
    ("long jump speed", 0.2, |t| &mut t.long_min),
    ("climb velocity", 0.2, |t| &mut t.climb_vy),
    ("climb boost height", 0.2, |t| &mut t.wcb_height),
    ("climb boost limit", 0.01, |t| &mut t.wcb_fail),
    ("wallrun time", 0.1, |t| &mut t.wallrun_time),
    ("wallrun gravity", 0.2, |t| &mut t.wallrun_gravity),
    ("bare dash", 0.2, |t| &mut t.dash_bare),
    ("charged dash", 0.2, |t| &mut t.dash_charged),
    ("edge jump", 0.05, |t| &mut t.edge_jump),
    ("air drag", 0.05, |t| &mut t.air_drag),
    ("slide seconds", 0.1, |t| &mut t.slide_time),
    ("wall kick out", 0.2, |t| &mut t.kick_out),
    ("roll window", 0.05, |t| &mut t.roll_window),
];

pub fn setup(mut commands: Commands, root: Query<Entity, With<HudRoot>>) {
    let Ok(root) = root.single() else { return };
    let panel = commands
        .spawn((
            Panel,
            Node {
                position_type: PositionType::Absolute,
                left: px(24),
                top: px(24),
                padding: UiRect::all(px(16)),
                border_radius: BorderRadius::all(px(6)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.01, 0.03, 0.06, 0.80)),
            Visibility::Hidden,
        ))
        .with_child((PanelText, Text::default(), text(17.0, 500, Color::srgb(0.88, 0.95, 1.0))))
        .id();
    crate::safe_cmd::try_add_child(&mut commands, root, panel);
}

#[allow(clippy::too_many_arguments)]
pub fn overlay(
    mut o: ResMut<Overlay>,
    (keys, mouse, settings, chat): (Res<ButtonInput<KeyCode>>, Res<ButtonInput<MouseButton>>, Res<Settings>, Res<ChatBox>),
    focus: Res<Focus>,
    mut stage: Stage,
    diag: Res<DiagnosticsStore>,
    mut panel: Query<&mut Visibility, With<Panel>>,
    mut label: Query<&mut Text, With<PanelText>>,
    time: Res<Time>,
    mut worst: Local<f32>,
) {
    let hit = |a: Action| settings.binds.just_pressed(a, &keys, &mouse);
    let free = stage.contest.now == Now::Free && stage.trials.active.is_none();
    if hit(Action::DebugOverlay) && !chat.open {
        o.open = !o.open;
        o.timer = 0.0;
    }
    if focus.game && hit(Action::Respawn) {
        let player = &mut stage.player;
        player.sim.respawn();
        if free {
            let (p, y) = (player.sim.pos, player.sim.yaw);
            player.teleport(p, y);
        }
    }
    for mut v in &mut panel {
        v.set_if_neq(if o.open { Visibility::Inherited } else { Visibility::Hidden });
    }
    *worst = worst.max(time.delta_secs());
    if !o.open {
        return;
    }
    if focus.game {
        for (k, d) in [KeyCode::F6, KeyCode::F7, KeyCode::F8, KeyCode::F9].into_iter().zip(District::ALL) {
            if keys.just_pressed(k) {
                stage.table().clear();
                let s = stage.city.city.spawn(d);
                stage.player.teleport(s.pos, s.yaw);
            }
        }
        if keys.just_pressed(KeyCode::F11) {
            // Watch the built-in runner do the nearest course.
            let here = stage.player.sim.pos;
            stage.table().clear();
            let city = &stage.city;
            if let Some(c) = city.city.courses.iter().min_by(|a, b| a.gates[0].distance(here).total_cmp(&b.gates[0].distance(here))) {
                let mut worn = stage.profile.data.loadout;
                c.kit.wear(&mut worn);
                stage.player.teleport(c.path[0].pos + Vec3::Y * 0.05, c.start_yaw);
                stage.player.bot = Some(Bot::new(c.path.clone(), c.path[0].pos));
                stage.player.lent = (c.kit != Kit::None).then_some(worn);
            }
        }
        if keys.just_pressed(KeyCode::KeyT) {
            o.towers_open = !o.towers_open;
            o.timer = 0.0;
        }
        if o.towers_open {
            let count = stage.city.city.interiors.len();
            if count > 0 {
                if keys.just_pressed(KeyCode::BracketLeft) || keys.just_pressed(KeyCode::ArrowUp) {
                    o.tower_pick = (o.tower_pick + count - 1) % count;
                    o.timer = 0.0;
                }
                if keys.just_pressed(KeyCode::BracketRight) || keys.just_pressed(KeyCode::ArrowDown) {
                    o.tower_pick = (o.tower_pick + 1) % count;
                    o.timer = 0.0;
                }
                let to_lobby = keys.just_pressed(KeyCode::Enter);
                let to_roof = keys.just_pressed(KeyCode::PageUp);
                if to_lobby || to_roof {
                    stage.table().clear();
                    let idx = o.tower_pick % count;
                    let house = &stage.city.city.interiors[idx];
                    if to_roof {
                        let b = &stage.city.city.buildings[house.building];
                        let at = Vec3::new(house.shaft.x + 3.2, b.roof + 0.1, house.shaft.y);
                        let yaw = shared::movement::yaw_of(Vec3::new(house.shaft.x, b.roof, house.shaft.y) - at);
                        stage.player.teleport(at, yaw);
                    } else if let Some(&door_i) = house.entries.first() {
                        let d = stage.city.city.features.doors[door_i];
                        let at = d.pos + d.normal * 3.0 + Vec3::Y * 0.05;
                        let yaw = shared::movement::yaw_of(-d.normal);
                        stage.player.teleport(at, yaw);
                    }
                    o.timer = 0.0;
                }
            }
        } else {
            let n = FIELDS.len();
            if keys.just_pressed(KeyCode::BracketLeft) {
                o.pick = (o.pick + n - 1) % n;
            }
            if keys.just_pressed(KeyCode::BracketRight) {
                o.pick = (o.pick + 1) % n;
            }
            let d = keys.just_pressed(KeyCode::Equal) as i32 - keys.just_pressed(KeyCode::Minus) as i32;
            if d != 0 {
                let (_, step, get) = FIELDS[o.pick];
                let v = get(&mut stage.player.tune);
                *v = (*v + step * d as f32).max(0.0);
                o.timer = 0.0;
            }
            if keys.just_pressed(KeyCode::Digit0) {
                stage.player.tune = Tuning::default();
                o.timer = 0.0;
            }
        }
    }
    o.timer -= time.delta_secs();
    if o.timer > 0.0 {
        return;
    }
    o.timer = 0.2;
    let get = |p| diag.get(p).and_then(|d| d.smoothed()).unwrap_or(0.0);
    let player = &mut *stage.player;
    let (city, session) = (&stage.city, &stage.session);
    let p = &player.sim;
    let place = city.city.district_at(p.pos).map_or("Outskirts", |d| city.city.district_name(d));
    let net = session.net.as_ref().map_or("offline".to_string(), |n| {
        let s = &n.stats;
        let secs = (n.clock_ms() as f32 / 1000.0).max(1.0);
        format!(
            "ping {:.0} ms   loss {:.1}%   in {:.1} kB/s   out {:.1} kB/s\n{} players   {}",
            s.rtt_ms,
            s.loss * 100.0,
            s.bytes_in as f32 / secs / 1000.0,
            s.bytes_out as f32 / secs / 1000.0,
            n.players.len(),
            n.server()
        )
    });
    let mut s = format!(
        "{:.0} FPS   {:.2} ms   worst {:.1} ms   {:.0} entities   [{}]\n{net}\n\n{place}   seed {}\n{:.1}  {:.1}  {:.1}\n{}   {:.1} m/s   up {:.1}\n\n",
        get(&FrameTimeDiagnosticsPlugin::FPS),
        get(&FrameTimeDiagnosticsPlugin::FRAME_TIME),
        *worst * 1000.0,
        get(&EntityCountDiagnosticsPlugin::ENTITY_COUNT),
        city.city.mode.label(),
        city.city.seed,
        p.pos.x,
        p.pos.y,
        p.pos.z,
        p.state.label(),
        p.speed(),
        p.vel.y,
    );
    *worst = 0.0;
    if o.towers_open {
        let sp = city.city.spawn(District::Starter).pos;
        let total = city.city.interiors.len();
        s += &format!("ENTERABLE TOWERS ({total} buildings)   [T] back to tuning\n");
        let start = o.tower_pick.saturating_sub(6);
        let end = (start + 14).min(total);
        for k in start..end {
            let h = &city.city.interiors[k];
            let b = &city.city.buildings[h.building];
            let dist = Vec2::new(b.center().x, b.center().y).distance(Vec2::new(sp.x, sp.z));
            let mark = if k == o.tower_pick { ">" } else { " " };
            let tag = if b.district == District::Starter && dist < 65.0 { " [SPAWN]" } else { "" };
            s += &format!("{mark} #{:02} {:<20} {} fl   {:.0} m from spawn{tag}\n", k + 1, city.city.district_name(b.district), h.floors.len(), dist);
        }
        s += "\n[ ] / Up Down select   Enter lobby door   PgUp rooftop penthouse\n";
    } else {
        for (i, (name, _, get)) in FIELDS.iter().enumerate() {
            // A slider: half way is what the game ships with.
            let (v, usual) = (*get(&mut player.tune), *get(&mut Tuning::default()));
            let at = ((v / usual.max(1e-3)) * 6.0).round().clamp(0.0, 12.0) as usize;
            s += &format!("{} [{}|{}] {name}  {v:.2}\n", if i == o.pick { ">" } else { "  " }, "=".repeat(at), "-".repeat(12 - at));
        }
        s += "[ ] pick    - = change    0 reset    T Enterable Towers\n";
    }
    s += &format!(
        "\nF6 Starter   F7 Downtown   F8 Industrial   F9 Spire\nF11 watch the runner   F10 telemetry   {} respawn   {} restart trial",
        settings.binds.short(Action::Respawn),
        settings.binds.short(Action::RestartTrial)
    );
    for mut t in &mut label {
        t.0 = s.clone();
    }
}

/// Whether a point is within something solid, where nobody can ever stand.
fn buried(city: &shared::city::City, at: Vec3) -> bool {
    city.solids.iter().filter(|s| s.collides()).any(|s| (s.rot.inverse() * (at - s.center)).abs().cmplt(s.half).all())
}

/// Pictures from inside a wall look like broken lighting, so there are none.
pub fn real_places(args: Res<Args>, city: Res<crate::city_view::CityRes>) {
    for [x, y, z, ..] in args.views.iter().chain(&args.at) {
        if buried(&city.city, Vec3::new(*x, *y, *z)) {
            eprintln!("error: {x},{y},{z} is inside a building");
            std::process::exit(2);
        }
    }
}

/// `--bot`, `--shot` and `--bench`.
#[allow(clippy::too_many_arguments)]
pub fn automate(
    mut commands: Commands,
    args: Res<Args>,
    screen: Res<State<Screen>>,
    (mut stage_, mut board): (Stage, ResMut<Board>),
    time: Res<Time<Real>>,
    mut exit: MessageWriter<AppExit>,
    (mut clock, mut stage, mut frames, mut unseen): (Local<f32>, Local<u32>, Local<Vec<f32>>, Local<u32>),
    windows: Query<&Window>,
    mut shot: ResMut<ShotIndex>,
    mut laps: ResMut<crate::laps::Laps>,
    (mut tools, mut menu, mut focus, mut tips, mut active_mode, mut feed): (
        ResMut<Overlay>,
        ResMut<Menu>,
        ResMut<Focus>,
        ResMut<Tips>,
        Option<ResMut<crate::modes_client::ActiveMode>>,
        Option<ResMut<crate::hud::Feed>>,
    ),
    (mut keys, mut mouse, mut settings): (ResMut<ButtonInput<KeyCode>>, ResMut<ButtonInput<MouseButton>>, ResMut<Settings>),
    (mut pace, diag, curtain, warped, mut fg): (Option<ResMut<crate::pace::Pace>>, Res<DiagnosticsStore>, Option<Res<Curtain>>, Option<Res<crate::frame_warp::Reports>>, Option<ResMut<crate::frame_gen::FgStats>>),
) {
    if args.shot.is_none() && args.bench.is_none() && args.bot.is_none() {
        return;
    }
    let ready = *screen.get() == Screen::Playing || args.launch == crate::args::Launch::Menu;
    // Nothing is worth a picture or a measurement before the whole world is there.
    if !ready || curtain.is_some_and(|c| !c.up) {
        return;
    }
    *clock += time.delta_secs().min(0.1);
    if *stage == 0 && *clock > 0.6 {
        *stage = 1;
        if args.follow > 0 || args.ui.is_some() {
            tips.silence();
        }
        if !args.gear.is_empty() {
            let g = |i: usize| args.gear.get(i).copied().unwrap_or(0);
            stage_.profile.data.sandbox = true;
            stage_.profile.data.loadout = Loadout {
                glove: Glove::from_index(g(0)),
                left: LeftGear::from_index(g(1)),
                back: BackGear::from_index(g(2)),
                leg: LegGear::from_index(g(3)),
                hip: HipGear::from_index(g(4)),
                glove_skin: g(5) as u8,
                left_skin: g(6) as u8,
                accent: g(7) as u8,
                glowing: g(8) > 0,
                cycle: g(9) as u8,
            };
        }
        if let Some(b) = args.bot {
            // `--ui mission` and so on: the runner does that instead of a trial.
            let now = match args.ui.as_deref() {
                Some("mission") => Now::Mission(b),
                Some("race") => Now::Race(b),
                Some("lesson") => Now::Lesson(b / 10, b % 10),
                _ => Now::Trial(b, false),
            };
            stage_.table().start(now);
            let city = &stage_.city.city;
            let path = match now {
                Now::Mission(m) => Some(city.missions[m].path.clone()),
                Now::Trial(c, _) => Some(city.courses[c].path.clone()),
                _ => None,
            };
            stage_.player.bot = path.map(|p| Bot::new(p.clone(), p[0].pos));
        }
        match args.ui.as_deref() {
            Some("tools") => tools.open = true,
            Some("pause") => menu.open(Page::Pause),
            Some("modes") => menu.open(Page::Modes),
            Some("tag") => {
                if let Some(a) = active_mode.as_deref_mut() {
                    a.pending = Some(crate::modes_client::PendingMode::Tag(shared::modes::TagVariant::Classic));
                }
                if let Some(f) = feed.as_deref_mut() {
                    f.ping_save("SAVED SLOT 1  |  SLOTS 1-5", crate::ui::CYAN);
                }
            }
            Some("hideseek") => {
                if let Some(a) = active_mode.as_deref_mut() {
                    a.pending = Some(crate::modes_client::PendingMode::HideSeek { player_seeker: false });
                }
            }
            Some("lava") => {
                if let Some(a) = active_mode.as_deref_mut() {
                    a.pending = Some(crate::modes_client::PendingMode::FloorIsLava);
                }
            }
            Some("glass_thruster") => {
                stage_.profile.data.sandbox = true;
                stage_.profile.data.loadout.leg = LegGear::Thrusters;
                stage_.player.loadout.leg = LegGear::Thrusters;
                if let Some(pane) = stage_.city.city.features.doors.iter().find(|d| d.kind == shared::world::DoorKind::Pane).copied() {
                    let yaw = shared::movement::yaw_of(-pane.normal);
                    let start = pane.pos + pane.normal * 2.6 + Vec3::Y * 0.08;
                    stage_.player.teleport(start, yaw);
                    stage_.player.pitch = 0.0;
                    stage_.player.sim.pitch = 0.0;
                    stage_.player.sim.vel = -pane.normal * 18.5;
                    stage_.player.sim.grounded = true;
                    stage_.player.sim.thrust_cap = 26.5;
                }
            }
            Some("legacy_fan_billboard") => {
                // Pair a prominent rooftop updraft fan with a nearby large facade billboard
                // so both read crisply in one shot.
                let mut best: Option<(f32, Vec3, f32, f32)> = None;
                for fan in stage_.city.city.fans.iter().filter(|f| f.radius >= 1.5) {
                    for plate in stage_
                        .city
                        .city
                        .solids
                        .iter()
                        .filter(|s| s.surface == shared::world::Surface::Plate && s.half.max_element() >= 3.5)
                    {
                        let d_vec = Vec3::new(fan.pos.x - plate.center.x, 0.0, fan.pos.z - plate.center.z);
                        let hdist = d_vec.length();
                        if !(18.0..=85.0).contains(&hdist) || plate.center.y < fan.pos.y - 8.0 {
                            continue;
                        }
                        let dir = d_vec / hdist;
                        let spot = Vec3::new(fan.pos.x, fan.pos.y - 0.87, fan.pos.z) + dir * 7.0;
                        let on_roof = stage_.city.world.cast_ray(spot + Vec3::Y * 1.2, Vec3::NEG_Y, 2.2).is_some();
                        if !on_roof {
                            continue;
                        }
                        let eye = spot + Vec3::Y * 1.65;
                        let to_bill = plate.center - eye;
                        let blocked = stage_
                            .city
                            .world
                            .cast_ray(eye, to_bill.normalize_or(Vec3::Z), (to_bill.length() - 2.5).max(1.0))
                            .is_some();
                        if blocked {
                            continue;
                        }
                        let score = hdist + (plate.center.y - eye.y).abs() * 0.4;
                        if best.is_none_or(|(bs, ..)| score < bs) {
                            let yaw = shared::movement::yaw_of(Vec3::new(plate.center.x - spot.x, 0.0, plate.center.z - spot.z));
                            let aim_y = (plate.center.y * 0.55 + fan.pos.y * 0.45) - eye.y;
                            let pitch = (aim_y / (to_bill.length() * 0.65).max(10.0)).atan().clamp(-0.08, 0.14);
                            best = Some((score, spot, yaw, pitch));
                        }
                    }
                }
                if let Some((_, spot, yaw, pitch)) = best {
                    stage_.player.teleport(spot, yaw);
                    stage_.player.pitch = pitch;
                    stage_.player.sim.pitch = pitch;
                } else if let Some(fan) = stage_.city.city.fans.iter().find(|f| f.radius >= 1.5).copied() {
                    let spot = fan.pos + Vec3::new(0.0, -0.87, 7.5);
                    let safe = if stage_.city.world.cast_ray(spot + Vec3::Y * 1.0, Vec3::NEG_Y, 3.0).is_some() {
                        spot
                    } else {
                        fan.pos + Vec3::new(0.0, 2.5, 9.0)
                    };
                    let yaw = shared::movement::yaw_of(Vec3::new(fan.pos.x - safe.x, 0.0, fan.pos.z - safe.z));
                    stage_.player.teleport(safe, yaw);
                    stage_.player.pitch = -0.14;
                    stage_.player.sim.pitch = -0.14;
                }
            }
            Some("glass") => {
                if let Some(pane) = stage_.city.city.features.doors.iter().find(|d| d.kind == shared::world::DoorKind::Pane).copied() {
                    let yaw = shared::movement::yaw_of(-pane.normal);
                    let start = pane.pos + pane.normal * 3.2 + Vec3::Y * 0.08;
                    stage_.player.teleport(start, yaw);
                    stage_.player.pitch = 0.0;
                    stage_.player.sim.pitch = 0.0;
                    stage_.player.sim.vel = -pane.normal * 16.5;
                    stage_.player.sim.grounded = true;
                }
            }
            Some(s @ ("courses" | "missions" | "races" | "lessons")) => {
                board.turn_to(match s {
                    "courses" => Tab::Trials,
                    "missions" => Tab::Missions,
                    "races" => Tab::Races,
                    _ => Tab::Lessons,
                });
                menu.open(Page::Board);
            }
            Some("reborn_tech") => {
                stage_.profile.data.sandbox = true;
                let kit = shared::loadout::RebornLoadout {
                    glove: shared::loadout::RebornGlove::Drifter,
                    primary: shared::loadout::RebornPrimary::SwingGrappler,
                    yank_tier: 3,
                    swing_tier: 3,
                    cable: shared::loadout::RebornCable::CableGlider,
                    binoculars: true,
                    surge: true,
                    ..Default::default()
                };
                stage_.profile.data.reborn_loadout = kit;
                stage_.player.sim.reborn_loadout = kit;
                let spot = Vec3::new(-24.0, 22.08, 340.0);
                stage_.player.teleport(spot, -1.22);
                stage_.player.pitch = 0.08;
                stage_.player.sim.pitch = 0.08;
            }
            Some("reborn_kit") => {
                stage_.profile.data.sandbox = true;
                let kit = shared::loadout::RebornLoadout {
                    glove: shared::loadout::RebornGlove::Drifter,
                    primary: shared::loadout::RebornPrimary::SwingGrappler,
                    yank_tier: 3,
                    swing_tier: 3,
                    cable: shared::loadout::RebornCable::CableGlider,
                    binoculars: true,
                    surge: true,
                    ..Default::default()
                };
                stage_.profile.data.reborn_loadout = kit;
                stage_.player.sim.reborn_loadout = kit;
                menu.open(Page::Loadout);
            }
            Some("foundry") => {
                let spot = Vec3::new(-126.0, 0.54, -427.0);
                let target = Vec3::new(-145.5, 5.5, -458.0);
                let yaw = shared::movement::yaw_of(target - spot);
                stage_.player.teleport(spot, yaw);
                stage_.player.pitch = 0.10;
                stage_.player.sim.pitch = 0.10;
            }
            Some("settings") => menu.open(Page::Settings),
            Some("v12_yank_lock") => {
                stage_.profile.data.sandbox = true;
                let mut rl = shared::loadout::RebornLoadout {
                    primary: shared::loadout::RebornPrimary::YankGrappler,
                    yank_tier: 3,
                    ..Default::default()
                };
                rl.set_tier(shared::loadout::RebornPrimary::YankGrappler, 3);
                stage_.profile.data.reborn_loadout = rl;
                stage_.player.sim.reborn_loadout = rl;
                // Crystal Plaza rooftop aiming straight at adjacent tower roof lip (~18 m away).
                let spot = Vec3::new(-32.0, 22.05, 340.0);
                let target = Vec3::new(-10.0, 22.0, 340.0);
                let yaw = shared::movement::yaw_of(target - spot);
                stage_.player.teleport(spot, yaw);
                stage_.player.pitch = 0.04;
                stage_.player.sim.pitch = 0.04;
            }
            Some("v12_swing_active") => {
                stage_.profile.data.sandbox = true;
                let rl = shared::loadout::RebornLoadout {
                    primary: shared::loadout::RebornPrimary::SwingGrappler,
                    swing_tier: 3,
                    ..Default::default()
                };
                stage_.profile.data.reborn_loadout = rl;
                stage_.player.sim.reborn_loadout = rl;
                // Directly over Swing Canyon gap facing s1 glass facade so Swing III latches a live 3D cable!
                let spot = Vec3::new(305.0, 52.0, 12.0);
                stage_.player.teleport(spot, 0.0);
                stage_.player.pitch = 0.22;
                stage_.player.sim.pitch = 0.22;
                stage_.player.sim.grounded = false;
                stage_.player.sim.vel = Vec3::new(0.0, 0.0, -12.0);
            }
            Some("v12_reborn_kit_sandbox") => {
                stage_.profile.data.sandbox = true;
                let rl = shared::loadout::RebornLoadout {
                    primary: shared::loadout::RebornPrimary::SwingGrappler,
                    swing_tier: 3,
                    yank_tier: 3,
                    ..Default::default()
                };
                stage_.profile.data.reborn_loadout = rl;
                stage_.player.sim.reborn_loadout = rl;
                menu.open(Page::Loadout);
            }
            Some("v12_swingbars") => {
                // Solid footing on s0 rooftop (x in [290,320], z in [26,54], y=48) framing the anchored
                // crimson Swing Bar, steel baseplates, vertical posts, booms & 45-deg gussets cleanly!
                let spot = Vec3::new(313.8, 48.05, 31.0);
                let look = Vec3::new(305.0, 49.8, 22.8);
                let yaw = shared::movement::yaw_of(Vec3::new(look.x - spot.x, 0.0, look.z - spot.z));
                let pitch = ((look.y - (spot.y + 1.65)) / ((look.x - spot.x).hypot(look.z - spot.z))).atan();
                stage_.player.teleport(spot, yaw);
                stage_.player.pitch = pitch;
                stage_.player.sim.pitch = pitch;
                stage_.player.sim.grounded = true;
            }
            Some("v12_lava_parkour") => {
                if let Some(a) = active_mode.as_deref_mut() {
                    a.pending = Some(crate::modes_client::PendingMode::FloorIsLava);
                }
            }
            Some("gameplay") => menu.open(Page::Gameplay),
            Some("visuals") => menu.open(Page::Visuals),
            Some("loadout" | "loadoutarm" | "loadoutback" | "loadoutglove" | "loadoutleg") => menu.open(Page::Loadout),
            Some("binds") => menu.open(Page::Keybinds),
            Some("graphics") => menu.open(Page::Graphics),
            Some("environment") => menu.open(Page::Environment),
            Some("liveconsent") => menu.open(Page::LiveWeatherConsent),
            Some("saved") => menu.open(Page::SavedPositions),
            _ => {}
        }
    }
    if *stage >= 1 && args.ui.as_deref() == Some("reborn_tech") {
        let spot = Vec3::new(-24.0, 22.08, 340.0);
        let fwd = shared::movement::look_flat(-1.22);
        stage_.player.sim.pos = spot;
        stage_.player.sim.vel = fwd * 22.5;
        stage_.player.sim.reborn_flow = 0.86;
        stage_.player.sim.powerslide = true;
        stage_.player.sim.grounded = true;
        stage_.player.sim.state = shared::movement::MoveState::Slide;
        stage_.player.yaw = -1.22;
        stage_.player.pitch = 0.08;
        stage_.player.sim.yaw = -1.22;
        stage_.player.sim.pitch = 0.08;
    }
    if *stage >= 1 && args.ui.as_deref() == Some("v12_swing_active") {
        let spot = Vec3::new(305.0, 52.0, 12.0);
        if *unseen == 0 {
            *unseen = 1;
            stage_.player.teleport(spot, 0.0);
            stage_.player.pitch = 0.20;
            stage_.player.sim.pitch = 0.20;
            stage_.player.sim.grounded = false;
            stage_.player.sim.vel = Vec3::new(0.0, 0.0, -12.0);
            let inp = shared::movement::MoveInput { left: true, yaw: 0.0, pitch: 0.20, ..Default::default() };
            let tune = stage_.player.tune;
            stage_.player.sim.step(&inp, &stage_.city.world, &stage_.city.city.features, &tune, shared::SIM_DT);
        } else if stage_.player.sim.cable().is_none() {
            stage_.player.teleport(spot, 0.0);
            stage_.player.sim.grounded = false;
            let inp = shared::movement::MoveInput { left: true, yaw: 0.0, pitch: 0.20, ..Default::default() };
            let tune = stage_.player.tune;
            stage_.player.sim.step(&inp, &stage_.city.world, &stage_.city.city.features, &tune, shared::SIM_DT);
        }
    }
    if *stage >= 1 && matches!(args.ui.as_deref(), Some("lava" | "v12_lava_parkour")) && stage_.city.city.is_lava_map && *unseen == 0 {
        *unseen = 1;
        let lava_y = 44.0f32;
        if let Some(a) = active_mode.as_deref_mut() {
            a.ranked_banner = None;
            if let Some(l) = &mut a.lava {
                l.phase = shared::modes::LavaPhase::Rising;
                l.countdown_left = 0.0;
                l.lava_y = lava_y;
                l.winner.clear();
                l.winner_id = None;
                for p in &mut l.players {
                    p.alive = true;
                }
                // Place animated bots squarely on the visible T1->T2 parkour crossing & T2 roof!
                let bot_spots = [
                    (Vec3::new(38.0, 62.05, 68.0), Vec3::new(0.0, 0.0, -9.5), shared::movement::MoveState::Run),
                    (Vec3::new(38.0, 62.05, 45.0), Vec3::new(0.0, 0.0, -10.5), shared::movement::MoveState::Run),
                    (Vec3::new(38.0, 94.05, 4.0), Vec3::new(0.0, 0.0, -9.8), shared::movement::MoveState::Run),
                ];
                for ((id, _, _, sim), (spot, vel, st)) in a.lava_bots.iter_mut().zip(bot_spots) {
                    sim.pos = spot;
                    sim.vel = vel;
                    sim.yaw = shared::movement::yaw_of(vel);
                    sim.state = st;
                    sim.grounded = true;
                    l.update_pos(*id, spot);
                }
            }
        }
        // Stand SOLIDLY on T1 rooftop (x in [26,50], z in [64.5,88.5], y=62.0) looking NNW across
        // T1->T2 (anchored Swing Bar in Reborn / Billboard Wallrun in Legacy), rising magma below,
        // running forward-facing bots, and the 285 m Apex Summit Tower & Dot!
        let pos = Vec3::new(47.2, 62.05, 83.5);
        let look = Vec3::new(28.0, 74.0, 34.0);
        let yaw = shared::movement::yaw_of(Vec3::new(look.x - pos.x, 0.0, look.z - pos.z));
        let pitch = ((look.y - (pos.y + 1.65)) / ((look.x - pos.x).hypot(look.z - pos.z))).atan();
        stage_.player.teleport(pos, yaw);
        stage_.player.pitch = pitch;
        stage_.player.sim.pitch = pitch;
        stage_.player.sim.grounded = true;
    }
    let player = &mut *stage_.player;
    if let Some("race") = args.ui.as_deref()
        && *stage >= 1
        && player.bot.is_none()
        && let (Some(k), Some(t)) = (stage_.racing.mine, stage_.racing.time())
        && t < 1.0
    {
        // Off with the others.
        let line = &stage_.city.city.races[k];
        player.bot = Some(Bot::new(line.path.clone(), player.sim.pos));
    }
    if stage_.racing.mine.is_some() && *stage >= 1 && *clock > 2.0 && *unseen == 0 && args.ui.as_deref() == Some("race") {
        *unseen = 1;
        stage_.racing.ready_key(&mut stage_.session);
    }
    if let Some([x, y, z, yaw, pitch]) = args.at.filter(|_| *stage >= 1) {
        if player.sim.pos.distance(Vec3::new(x, y, z)) > 3.0 {
            player.teleport(Vec3::new(x, y, z), yaw.to_radians());
        }
        (player.yaw, player.pitch) = (yaw.to_radians(), pitch.to_radians());
    }
    if *stage >= 1
        && let Some(scene) = args.ui.as_deref()
    {
        let held = play_scene(scene, *clock - 0.6, player, &mut focus);
        for (action, down) in held {
            match (settings.binds.get(action).first(), down) {
                (Some(Bind::Key(k)), true) => keys.press(*k),
                (Some(Bind::Key(k)), false) => keys.release(*k),
                (Some(Bind::Mouse(m)), true) => mouse.press(*m),
                (Some(Bind::Mouse(m)), false) => mouse.release(*m),
                (None, _) => {}
            }
        }
    }
    if let Some(path) = &args.shot {
        // One picture per view, or a single one of whatever is on screen.
        let n = args.views.len().max(args.follow).max(1);
        if *stage >= 1 && *clock > args.after + (*stage - 1) as f32 * 1.6 {
            let i = *stage as usize - 1;
            if i < n {
                let name = path.file_stem().unwrap_or_default().to_string_lossy();
                let file = if n > 1 { path.with_file_name(format!("{name}-{i}.png")) } else { path.clone() };
                commands.spawn(Screenshot::primary_window()).observe(save_to_disk(file));
                *stage += 1;
            } else {
                exit.write(AppExit::Success);
            }
        }
        // Switch a little after each capture so it is not cut short.
        let due = (*stage as usize).saturating_sub(1);
        if due > 0 && *clock > args.after + (due - 1) as f32 * 1.6 + 0.3 {
            shot.0 = due.min(n - 1);
        }
    }
    if args.bench.is_some() && args.ui.as_deref() == Some("modes") && *clock > 5.5 {
        // Every way of queueing and showing frames, one after the other.
        let k = ((*clock - 5.5) / 0.7) as usize;
        let want = (Sync::ALL[k / 3 % 3], Latency::ALL[k % 3], Lighting::ALL[k / 2 % 3], Preset::ALL[k / 5 % 4]);
        let g = &settings.graphics;
        if (g.sync, g.low_latency, g.lighting, g.preset) != want {
            let g = &mut settings.graphics;
            (g.sync, g.low_latency, g.lighting, g.preset) = want;
            println!("now {} / {} / {} / {:?}", want.0.label(), want.1.label(), want.2.label(), want.3);
        }
    }
    if let Some(secs) = args.bench {
        // Skip start-up hitches: pipelines compile during the first seconds.
        if *clock > 5.5 {
            if frames.is_empty() {
                laps.reset();
                if let Some(p) = &mut pace {
                    p.take();
                }
                if let Some(w) = &warped {
                    w.take();
                }
                if let Some(f) = &mut fg {
                    f.reset_counters();
                }
            }
            frames.push(time.delta_secs());
            *unseen += windows.iter().any(|w| !w.focused) as u32;
        }
        if *clock > 5.5 + secs && !frames.is_empty() {
            let mut f = std::mem::take(&mut *frames);
            f.sort_by(f32::total_cmp);
            let mean = f.iter().sum::<f32>() / f.len() as f32;
            let var = f.iter().map(|x| (x - mean) * (x - mean)).sum::<f32>() / f.len() as f32;
            let stddev_ms = var.sqrt() * 1000.0;
            let at = |q: f32| f[((f.len() - 1) as f32 * q) as usize];
            println!(
                "bench: {} frames, avg {:.0} fps, median {:.0}, 1% low {:.0}, worst {:.1} ms, stddev {:.2} ms{}",
                f.len(),
                1.0 / mean,
                1.0 / at(0.5),
                1.0 / at(0.99),
                at(1.0) * 1000.0,
                stddev_ms,
                // Drivers hold windows in the background back, which measures nothing.
                if *unseen > 0 { format!("  NOT VALID: in the background for {} frames", *unseen) } else { String::new() }
            );
            if let Some(fstats) = fg.as_ref().filter(|x| x.active) {
                let total = (fstats.rendered_frames + fstats.generated_frames).max(1) as f32;
                let base_fps = (1.0 / mean) * (fstats.rendered_frames as f32 / total);
                println!(
                    "frame gen: 2x GPU active, displayed {:.0} fps, base rendered {:.0} fps ({} real + {} generated frames)",
                    1.0 / mean,
                    base_fps,
                    fstats.rendered_frames,
                    fstats.generated_frames
                );
            }
            println!("ms per frame, mean/worst: {}", laps.report());
            // What the graphics card spent on each part of the picture.
            // Only the last second, as milliseconds in each of its frames: work done once
            // while loading is not a cost of every frame, and some passes run several
            // times in one. A full history reaches less far back.
            let per_frame = |d: &bevy::diagnostic::Diagnostic| {
                let recent: Vec<_> = d.measurements().filter(|m| m.time.elapsed().as_secs_f64() < 1.0).collect();
                let full = d.history_len() >= d.get_max_history_length();
                let span = recent.first().filter(|_| full).map_or(1.0, |m| m.time.elapsed().as_secs_f64().max(1e-3));
                recent.iter().map(|m| m.value).sum::<f64>() * mean as f64 / span
            };
            let mut parts: Vec<(String, f64)> = diag
                .iter()
                .filter(|d| d.path().as_str().ends_with("elapsed_gpu"))
                .map(|d| (d.path().as_str().trim_start_matches("render/").trim_end_matches("/elapsed_gpu").to_string(), per_frame(d)))
                .filter(|p| p.1 > 0.04)
                .collect();
            parts.sort_by(|a, b| b.1.total_cmp(&a.1));
            println!("gpu ms: {:.1} together: {}", parts.iter().map(|p| p.1).sum::<f64>(), parts.iter().map(|(n, v)| format!("{n} {v:.2}")).collect::<Vec<_>>().join("   "));
            let hold = pace.as_ref().map_or(0.0, |p| p.hold_ms());
            if let Some(d) = pace.map(|mut p| p.take()).filter(|d| !d.is_empty()) {
                let sorted = |i: usize| {
                    let mut v: Vec<f32> = d.iter().map(|d| d[i] * 1000.0).collect();
                    v.sort_by(f32::total_cmp);
                    v
                };
                let at = |v: &[f32], q: f32| v[((v.len() - 1) as f32 * q) as usize];
                // The card's own time for a whole picture: also right while a limit or the
                // desktop holds the frame rate down.
                let (draw, paint) = (sorted(1), sorted(2));
                println!("per picture: card median {:.2} ms, 99% {:.2}; render thread median {:.2} ms, 99% {:.2}", at(&paint, 0.5), at(&paint, 0.99), at(&draw, 0.5), at(&draw, 0.99));
                let v = sorted(0);
                println!("input to finished picture: mean {:.1} ms, median {:.1}, 99% {:.1}, from {} frames, held {hold:.1} ms before it", v.iter().sum::<f32>() / v.len() as f32, at(&v, 0.5), at(&v, 0.99), v.len());
            }
            // The mouse, asked once more by the card when the picture was finished.
            let told = warped.map(|w| w.take()).unwrap_or_default();
            if !told.is_empty() {
                let mut late: Vec<f32> = told.iter().map(|t| t.late).collect();
                late.sort_by(f32::total_cmp);
                let at = |q: f32| late[((late.len() - 1) as f32 * q) as usize];
                let added = told.iter().map(|t| t.added.as_vec2().length()).sum::<f32>() / told.len() as f32;
                let turned = told.iter().map(|t| t.turned.as_vec2().length()).sum::<f32>() / told.len() as f32;
                println!("mouse to finished picture, warped: mean {:.2} ms, median {:.2}, 99% {:.2}, from {} frames; {added:.1} counts newer than the frame's own, {turned:.1} of them not foreseen", late.iter().sum::<f32>() / late.len() as f32, at(0.5), at(0.99), late.len());
            }
            exit.write(AppExit::Success);
        }
    }
}

/// Short looping situations for pictures of the hands and gear. All of them
/// start in Wallrun Alley, which every city has.
/// Returns the actions to hold down or let go of.
fn play_scene(scene: &str, t: f32, player: &mut Player, focus: &mut Focus) -> Vec<(Action, bool)> {
    use Action::*;
    use std::f32::consts::FRAC_PI_2;
    const LOOP: f32 = 1.6;
    // Start, velocity, yaw off the alley's direction, pitch, held keys with times.
    type Held = &'static [(Action, f32, f32)];
    let (at, vel, yaw, pitch, held): (Vec3, Vec3, f32, f32, Held) = match scene {
        "wallrun" => (Vec3::new(125.0, 66.6, -298.35), Vec3::new(10.0, 3.0, 0.0), -0.12, -0.04, &[(MoveForward, 0.0, 9.0), (UpMovement, 0.0, 0.3)]),
        "bounce" => (Vec3::new(152.0, 67.6, -298.0), Vec3::new(9.0, 1.0, 0.0), 0.35, 0.0, &[(MoveForward, 0.0, 9.0), (UseLeftArmGear, 0.10, 0.2)]),
        // Up the wall with the clamp, and a stim going in.
        "grip" => (Vec3::new(125.0, 66.6, -298.35), Vec3::new(10.7, 3.0, 0.0), -0.12, 0.75, &[(MoveForward, 0.0, 9.0), (UpMovement, 0.0, 0.3)]),
        "stim" => (Vec3::new(112.0, 66.1, -300.0), Vec3::ZERO, 0.0, -0.12, &[(UseBackGear, 0.2, 0.3)]),
        // Newer gear, each doing its thing.
        "pulse" => (Vec3::new(120.0, 80.0, -300.0), Vec3::new(9.0, 2.0, 0.0), 0.0, 0.10, &[(MoveForward, 0.0, 9.0), (UseLeftArmGear, 0.3, 0.4)]),
        "wingsuit" => (Vec3::new(112.0, 96.0, -300.0), Vec3::new(20.0, -3.0, 0.0), 0.0, -0.20, &[(MoveForward, 0.0, 9.0), (UseBackGear, 0.05, 0.15)]),
        "reset" => (Vec3::new(120.0, 80.0, -300.0), Vec3::new(9.0, 4.0, 0.0), 0.0, 0.0, &[(UseBackGear, 0.3, 0.4)]),
        "springs" => (Vec3::new(112.0, 66.1, -300.0), Vec3::ZERO, 0.0, -0.35, &[(UseBackGear, 0.2, 0.3)]),
        "jets" => (Vec3::new(120.0, 80.0, -300.0), Vec3::new(9.0, -2.0, 0.0), 0.0, -0.5, &[(MoveForward, 0.0, 9.0), (Crouch, 0.25, 0.5), (UpMovement, 0.3, 0.4)]),
        "phase" => (Vec3::new(112.0, 66.1, -300.0), Vec3::ZERO, 0.0, -0.06, &[(UseRightLeg, 0.2, 9.0)]),
        // The same, let go of: the jump itself.
        "blink" => (Vec3::new(112.0, 66.1, -300.0), Vec3::ZERO, 0.0, -0.06, &[(UseRightLeg, 0.2, 0.7)]),
        // The runner on the move, for looking at from outside.
        "run" => (Vec3::new(203.0, 66.06, -300.0), Vec3::new(10.7, 0.0, 0.0), 0.0, -0.10, &[(MoveForward, 0.0, 9.0)]),
        "strafesnow" => (Vec3::new(203.0, 66.06, -300.0), Vec3::new(6.0, 0.0, 0.0), FRAC_PI_2, -0.50, &[(MoveRight, 0.0, 9.0)]),
        "hang" => (Vec3::new(152.0, 68.6, -302.1), Vec3::ZERO, 0.0, -0.05, &[(DownMovement, 0.0, 0.25), (UseLeftArmGear, 0.05, 99.0)]),
        "glide" => (Vec3::new(120.0, 130.0, -300.0), Vec3::new(14.0, 0.0, 0.0), 0.0, -0.18, &[(MoveForward, 0.0, 99.0), (UseBackGear, 0.1, 0.2)]),
        // On a rope over a street of the default city, looking along it.
        "tether" => (Vec3::new(-299.6, 25.0, 265.5), Vec3::new(0.0, 1.0, -10.0), FRAC_PI_2, 0.10, &[(MoveForward, 0.0, 9.0), (UseLeftArmGear, 0.10, 0.2)]),
        "anchor" => (Vec3::new(-299.6, 24.0, 268.0), Vec3::new(0.0, 6.0, -6.0), FRAC_PI_2, 0.16, &[(MoveForward, 0.0, 9.0)]),
        // Thrown into the wall of the alley, and hanging there.
        "axe" => (Vec3::new(125.0, 68.0, -299.6), Vec3::new(3.0, 3.0, 0.0), -0.55, 0.45, &[(UseLeftArmGear, 0.10, 0.2)]),
        "redirect" => (Vec3::new(120.0, 80.0, -300.0), Vec3::new(9.0, -14.0, 0.0), 0.0, 0.0, &[(MoveForward, 0.0, 9.0), (UseLeftArmGear, 0.3, 0.4)]),
        // The deck, from outside best.
        "deck" => (Vec3::new(203.0, 66.06, -300.0), Vec3::new(12.0, 0.0, 0.0), 0.0, -0.12, &[(MoveForward, 0.0, 9.0), (UseBackGear, 0.4, 0.5)]),
        "parry" => (Vec3::new(203.0, 73.0, -300.0), Vec3::new(6.0, -12.0, 0.0), 0.0, -0.45, &[(MoveForward, 0.0, 9.0), (UseBackGear, 0.33, 0.40)]),
        "cut" => (Vec3::new(111.5, 45.05, -271.2), Vec3::new(8.0, 0.0, 0.0), 0.0, 0.0, &[(MoveForward, 0.0, 9.0), (UseBackGear, 0.42, 0.5)]),
        "door" => (Vec3::new(-570.5, 37.45, -21.7), Vec3::new(10.0, 0.0, 0.0), 0.0, -0.05, &[(MoveForward, 0.0, 9.0)]),
        // At the glass doors of a lobby, and through a pane eleven metres up.
        "lobby" => (Vec3::new(8.2, 0.25, -427.0), Vec3::ZERO, 0.0, -0.02, &[(Interact, 0.5, 0.6)]),
        "pane" => (Vec3::new(17.1, 11.45, -419.0), Vec3::new(0.0, 0.0, 10.0), -FRAC_PI_2, -0.04, &[(MoveForward, 0.0, 9.0)]),
        "upshift" => (Vec3::new(120.0, 80.0, -300.0), Vec3::new(9.0, -4.0, 0.0), 0.0, -0.5, &[(MoveForward, 0.0, 9.0), (UseLeftLeg, 0.3, 0.4)]),
        "canthrow" => (Vec3::new(120.0, 84.0, -300.0), Vec3::new(9.0, 0.0, 0.0), 0.0, -1.0, &[(MoveForward, 0.0, 9.0), (UseLeftLeg, 0.1, 0.32)]),
        "drink" => (Vec3::new(112.0, 66.1, -300.0), Vec3::ZERO, 0.0, -0.08, &[(UseLeftLeg, 2.0, 2.06)]),
        "scope" => (Vec3::new(112.0, 66.1, -300.0), Vec3::ZERO, 0.0, 0.02, &[(UseRightLeg, 0.3, 0.4)]),
        "skydive" => (Vec3::new(20.0, 420.0, -300.0), Vec3::new(8.0, -40.0, 0.0), 0.0, -0.45, &[(MoveForward, 0.0, 99.0)]),
        // A pole, then the other end.
        "cable" => (Vec3::new(112.0, 66.1, -300.0), Vec3::ZERO, 0.0, -0.36, &[(UseBackGear, 0.3, 0.4)]),
        "cableset" => (Vec3::new(112.0, 66.1, -300.0), Vec3::ZERO, 0.0, if t < 0.6 { -0.36 } else { -0.13 }, &[(UseBackGear, 0.3, 0.4), (UseLeftArmGear, 1.0, 1.1)]),
        // Turning hard under the canopy, one way or the other.
        "glideleft" | "glideright" => (Vec3::new(120.0, 185.0, -300.0), Vec3::new(17.0, 0.0, 0.0), if scene == "glideleft" { 1.3 * t.min(1.5) } else { -1.3 * t.min(1.5) }, -0.10, &[(MoveForward, 0.0, 99.0), (UseBackGear, 0.1, 0.2)]),
        "swing" => (Vec3::new(113.0, 66.1, -300.0), Vec3::new(9.0, 6.0, 0.0), -0.16, 0.26, &[(UseLeftArmGear, 0.1, 1.2)]),
        "slide" => (Vec3::new(205.0, 66.1, -300.0), Vec3::new(12.0, 0.0, 0.0), 0.0, -0.55, &[(MoveForward, 0.0, 9.0), (DownMovement, 0.0, 9.0)]),
        "look" => (Vec3::new(113.0, 66.1, -300.0), Vec3::ZERO, 0.0, -1.35, &[]),
        // Runs into a stash bag of the default city.
        "stash" => (Vec3::new(70.2, 24.75, 251.0), Vec3::ZERO, FRAC_PI_2, -0.22, &[(MoveForward, 0.0, 9.0)]),
        // From the edge of a roof of the default city, looking along it.
        "dropdown" => (Vec3::new(-556.0, 23.25, 561.03), Vec3::ZERO, 0.0, -0.10, &[(DownMovement, 0.35, 0.45)]),
        // Charge pressed again and again, for pictures of its bar.
        "charge" => (Vec3::new(112.0, 66.1, -300.0), Vec3::ZERO, 0.0, -0.12, &[(Charge, 0.2, 0.3)]),
        // Onto the wall, and off it again at once.
        "dash" => (Vec3::new(125.0, 66.6, -298.35), Vec3::new(10.7, 3.0, 0.0), -0.12, -0.04, &[(MoveForward, 0.0, 9.0), (UpMovement, 0.0, 0.22), (UpMovement, 0.30, 0.4)]),
        // Into the wall of the shaft, then away and up.
        "wcb" => (Vec3::new(265.35, 66.1, -300.0), Vec3::ZERO, 0.0, 0.1, &[(MoveForward, 0.0, 9.0), (UpMovement, 0.10, 0.13), (UpMovement, 0.165, 0.25)]),
        "downshift" => (Vec3::new(120.0, 100.0, -300.0), Vec3::new(14.0, 3.0, 0.0), 0.0, -0.35, &[(MoveForward, 0.0, 9.0), (Charge, 0.2, 0.6), (Crouch, 0.3, 0.6)]),
        // Over the rail of the second deck at dash speed, in Speed mode, into a slide.
        // Over the rail of the second deck: tapped, held, and the fast way.
        "monkey" => (Vec3::new(177.0, 66.06, -300.0), Vec3::new(13.0, 0.0, 0.0), 0.0, -0.10, &[(MoveForward, 0.0, 9.0), (UpMovement, 0.72, 0.78)]),
        "monkeyhop" => (Vec3::new(177.0, 66.06, -300.0), Vec3::new(13.0, 0.0, 0.0), 0.0, -0.10, &[(MoveForward, 0.0, 9.0), (UpMovement, 0.72, 1.05)]),
        "speedvault" => (Vec3::new(177.0, 66.06, -300.0), Vec3::new(13.0, 0.0, 0.0), 0.0, -0.10, &[(MoveForward, 0.0, 9.0), (UpMovement, 0.72, 0.78), (DownMovement, 1.0, 1.4)]),
        // One press of the vault key.
        // Over the edge of a roof at dash speed, flat, and on in a slide.
        "ledgevault" => (Vec3::new(-858.92, 16.85, -777.5), Vec3::new(25.0, 6.0, 0.0), 0.0, -0.10, &[(MoveForward, 0.0, 9.0), (UpMovement, 0.37, 0.47), (DownMovement, 0.40, 1.3)]),
        "vault" => (Vec3::new(112.0, 66.1, -300.0), Vec3::ZERO, 0.0, -0.12, &[(VaultSwap, 0.2, 0.3)]),
        "stand" => (Vec3::new(112.0, 66.1, -300.0), Vec3::ZERO, 0.0, -0.12, &[]),
        // Down from eighteen metres with a roll in time, and a fall that nobody survives.
        "roll" => (Vec3::new(113.0, 84.0, -300.0), Vec3::new(9.0, 0.0, 0.0), 0.0, -0.20, &[(MoveForward, 0.0, 9.0), (DownMovement, 1.17, 1.23)]),
        // Head first toward the street.
        "dive" => (Vec3::new(120.0, 118.0, -300.0), Vec3::new(12.0, 2.0, 0.0), 0.0, -0.45, &[(MoveForward, 0.0, 9.0), (Crouch, 0.25, 9.0)]),
        "fall" => (Vec3::new(20.0, 160.0, -300.0), Vec3::new(9.0, -21.0, 0.0), 0.0, -0.35, &[(MoveForward, 0.0, 9.0)]),
        // Ducked, wherever `--at` says.
        "duck" => {
            focus.game = true;
            return vec![(Crouch, t > 0.3)];
        }
        _ => return vec![],
    };
    focus.game = true;
    if matches!(scene, "speedvault" | "ledgevault") {
        player.sim.vault_mode = shared::movement::VaultMode::Speed;
    }
    let looping = !matches!(scene, "hang" | "glide" | "glideleft" | "glideright" | "look" | "stand" | "stash" | "vault" | "stim" | "phase" | "springs" | "axe" | "drink" | "scope" | "skydive" | "cable" | "cableset" | "tether");
    let k = if looping { t.rem_euclid(LOOP) } else { t };
    let last = if looping { (t - 0.03).rem_euclid(LOOP) } else { t - 0.03 };
    if (looping && last > k) || (!looping && last < 0.0) {
        player.teleport(at, -FRAC_PI_2);
        player.sim.vel = vel;
        if matches!(scene, "speedvault" | "ledgevault") {
            player.sim.vault_mode = VaultMode::Speed;
        }
    }
    // The boost needs the flick: round and up as soon as the hands are on.
    let (yaw, pitch) = if scene == "wcb" && k > 0.135 { (2.2, 0.95) } else { (yaw, pitch) };
    player.yaw = -FRAC_PI_2 + yaw;
    player.pitch = pitch;
    held.iter().map(|(a, ..)| (*a, held.iter().any(|(h, from, to)| h == a && (*from..*to).contains(&k)))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_camera_inside_a_building_is_noticed() {
        let city = shared::city::City::generate(shared::DEFAULT_SEED);
        assert!(buried(&city, Vec3::new(-25.0, 1.8, 40.0)));
        assert!(!buried(&city, Vec3::new(-39.0, 1.8, 56.0)));
    }
}
