//! Skyline: multiplayer rooftop parkour.

#![allow(clippy::too_many_arguments, clippy::type_complexity)]

mod args;
mod audio;
mod binds;
mod bones;
mod city_view;
mod clouds;
mod corner;
mod curtain;
mod debug;
mod dlss;
mod doors;
mod flesh;
mod fonts;
mod frame_gen;
mod fx;
mod frame_warp;
mod gauges;
mod glass;
mod graphics;
#[cfg(test)]
mod harness;
mod hand;
mod hud;
mod kit_fx;
mod laps;
mod lava;
mod life;
mod live_weather;
mod loadout_ui;
mod menu;
mod modes_client;
mod models;
mod pace;
mod player;
mod pose;
mod profile;
mod rays;
mod rig;
mod room;
mod safe_cmd;
mod sculpt;
mod session;
mod settings;
mod sky;
mod skybox;
mod soak;
mod stash;
mod studio;
mod textures;
mod toys;
mod trials;
mod board;
mod card;
mod contest;
mod icons;
mod missions;
mod races;
mod school;
mod ui;
mod upscale;
#[cfg(test)]
mod v13_mode_swap;
mod vehicles;
mod veil;
mod viewmodel;
mod weather;
mod weather_fx;

use args::Launch;
use settings::{Settings, WindowKind};
use bevy::camera::visibility::RenderLayers;
use bevy::diagnostic::{EntityCountDiagnosticsPlugin, FrameTimeDiagnosticsPlugin};
use bevy::prelude::*;
use bevy::render::RenderPlugin;
use bevy::render::settings::{MemoryHints, WgpuSettings};
use bevy::window::{MonitorSelection, WindowMode, WindowResolution};
use city_view::{CityMaterials, CityRes};
use session::{Screen, Session};
use shared::city::{City, District};

/// Work that must see this tick's movement before the frame is drawn.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
enum Phase {
    Input,
    World,
    Camera,
    Show,
    End,
}

fn main() {
    let args = args::parse();
    // What runners are made of takes a second, and nobody has to wait for it.
    rig::prepare();
    let mut settings = Settings::load();
    settings.gameplay.telemetry |= args.telemetry;
    if args.automated() {
        // Pictures and measurements should not depend on somebody's own keys.
        settings.binds = default();
        let g = &mut settings.graphics;
        *g = default();
        (g.sync, g.low_latency, g.fps_cap) = (args.sync.unwrap_or_default(), args.latency.unwrap_or_default(), args.cap.unwrap_or(0));
        g.frame_warp = args.warp.unwrap_or(true);
        g.frame_gen = args.frame_gen.unwrap_or(false);
        settings.visuals = settings::Visuals { third_person: args.third, body_transparency: args.fade.first().copied().unwrap_or(0.0), arms_transparency: args.fade.get(1).copied().unwrap_or(0.0), ..default() };
    }
    if let Some(m) = args.mode {
        settings.gameplay.mode = m;
    }
    let initial_mode = args.mode.unwrap_or(settings.gameplay.mode);
    settings.visuals.show_fps |= args.fps;
    let city = City::generate_mode(args.seed.unwrap_or(shared::DEFAULT_SEED), initial_mode);
    let spawn = city.spawn(District::Starter);

    let g = &settings.graphics;
    let windowed = args.windowed.or((g.window == WindowKind::Windowed).then(|| g.resolution.into()));
    let aside = args.shot.is_some() && args.windowed.is_some();
    let window = Window {
        title: "Skyline".into(),
        mode: if windowed.is_some() { WindowMode::Windowed } else { WindowMode::BorderlessFullscreen(MonitorSelection::Primary) },
        resolution: windowed.map_or_else(WindowResolution::default, |s| WindowResolution::new(s.x, s.y).with_scale_factor_override(1.0)),
        present_mode: pace::present_mode(settings.graphics.sync),
        desired_maximum_frame_latency: if settings.graphics.frame_gen { std::num::NonZero::new(3) } else { pace::queue_length(settings.graphics.low_latency) },
        // Pictures for checks are nobody's business: they come from beside the desktop, and
        // take nothing from whoever is working on it.
        position: if aside { WindowPosition::At(IVec2::new(-12_000, 200)) } else { WindowPosition::Automatic },
        focused: !aside,
        skip_taskbar: aside,
        ..default()
    };

    let mut player = player::Player::new(spawn.pos, spawn.yaw);
    player.sim.mode = initial_mode;
    let (measured, clear) = (args.bench.is_some(), args.clear);

    let mut app = App::new();
    dlss::DlssPlugin::prepare_card(&mut app);
    app
        .add_plugins(DefaultPlugins.set(WindowPlugin { primary_window: Some(window), ..default() }).set(RenderPlugin { render_creation: card().into(), ..default() }))
        .insert_resource(graphics::Quality::of(graphics::wanted(&settings, &args)))
        .insert_resource(CityRes::new(city))
        .insert_resource(player)
        .insert_resource(args)
        .insert_resource(settings)
        .insert_resource(profile::Profile::load())
        .add_plugins(game);
    // The mouse itself, read from Windows: no test listens to the real one.
    app.add_systems(PreUpdate, hand::gather.after(bevy::input::InputSystems)).add_systems(Update, hand::keep.run_if(resource_changed::<Settings>));
    app.insert_resource(corner::Hidden(clear));
    if measured {
        app.add_plugins(bevy::render::diagnostic::RenderDiagnosticsPlugin);
    }
    app.run();
}

/// The whole game, on top of Bevy's own plugins and what a run starts with. `main` adds
/// a window and a graphics card; the tests add neither, and run exactly this, in exactly
/// this order.
fn game(app: &mut App) {
    app
        .add_plugins((FrameTimeDiagnosticsPlugin::default(), EntityCountDiagnosticsPlugin::default()))
        .add_plugins((pace::PacePlugin, rays::RaysPlugin, dlss::DlssPlugin, upscale::UpscalePlugin, veil::VeilPlugin, clouds::CloudsPlugin, weather::WeatherPlugin, curtain::CurtainPlugin, glass::GlassPlugin, frame_gen::FrameGenPlugin, frame_warp::FrameWarpPlugin))
        .add_plugins((audio::AudioFx, laps::LapsPlugin, lava::LavaPlugin, city_view::CityMaterialsPlugin, modes_client::ModesPlugin, interface))
        .insert_resource(Time::<Fixed>::from_hz(shared::SIM_HZ))
        .insert_resource(GlobalAmbientLight::NONE)
        .add_message::<fx::SparkAt>()
        .add_message::<kit_fx::Show>()
        .init_resource::<CityMaterials>()
        .add_systems(
            Startup,
            (
                (player::spawn_camera, city_view::make_materials, rig::setup, session::setup, sky::setup),
                ((build_city, sky::flood), weather::setup, weather_fx::setup, trials::setup, contest::setup, (fx::setup, fx::blow, life::hang_lights), kit_fx::setup, toys::setup, doors::setup, viewmodel::setup, fx::rope, light_layers),
                launch,
            )
                .chain(),
        )
        .add_systems(OnEnter(Screen::Menu), session::leave)
        .add_systems(
            Update,
            (
                (session::receive, session::sync_city_mode, modes_client::tick_modes, room::tick, live_weather::tick, session::send, session::present, contest::show, trials::ghost, (upscale::fit, frame_gen::fit, graphics::apply, city_view::make_materials, weather::strike, sky::follow, sky::apply, sky::repaint, clouds::follow, rays::switch).chain(), sky::drift, (menu::window, pace::window, graphics::calm_shaders)).chain().in_set(Phase::World),
                (
                    (frame_warp::foresee, player::camera, frame_gen::capture_camera).chain().run_if(in_state(Screen::Playing)),
                    menu::backdrop.run_if(in_state(Screen::Menu)),
                )
                    .in_set(Phase::Camera),
                (
                    (fx::speed_lines, fx::wisps, fx::bursts, fx::puffs, fx::own_body, fx::sparks, fx::hook, fx::streaks, fx::fade, weather_fx::update).run_if(in_state(Screen::Playing)),
                    // Clothes change first, and only then is anything laid over them: a veil
                    // hung on a garment that comes off in the same frame takes the game down.
                    (
                        (viewmodel::dress, viewmodel::animate, viewmodel::body).chain().run_if(in_state(Screen::Playing)),
                        rig::attire,
                        viewmodel::see_through.run_if(in_state(Screen::Playing)),
                    )
                        .chain(),
                    (toys::furnish, doors::hang, toys::near, (toys::orbs, doors::work, doors::shards, toys::cables, toys::preview, toys::can, toys::axes).run_if(in_state(Screen::Playing))).chain(),
                    (kit_fx::pads, kit_fx::show, kit_fx::fade, kit_fx::echoes, kit_fx::hologram, kit_fx::pulse_aim).run_if(in_state(Screen::Playing)),
                    (rig::lod, rig::animate, rig::sometimes, rig::shimmer, rig::trails).chain().after(viewmodel::see_through),
                    (city_view::tidy, city_view::lod, city_view::refine, city_view::furnish, city_view::prune, city_view::switch_signals, life::populate, life::drive, life::throw, life::spin, life::lights, lava::sync_lava_world).chain(),
                    (stash::populate, stash::collect.run_if(in_state(Screen::Playing)), profile::bank, profile::autosave).chain(),
                    (audio::floor, audio::react.run_if(resource_exists::<audio::Floor>), audio::interface).chain(),
                    audio::loops,
                    weather::fall,
                    studio::attend,
                    frame_warp::aim.after(viewmodel::animate),
                    audio::radio,
                )
                    .in_set(Phase::Show),
            ),
        );
    app.add_systems(Update, (frame_warp::forget, soak::run).in_set(Phase::End));
}

/// Memory on the card is taken in pieces no larger than needed. The usual quarter of a
/// gigabyte at a time leaves a lot reserved and empty once modes have been switched.
fn card() -> WgpuSettings {
    WgpuSettings { memory_hints: MemoryHints::Manual { suballocated_device_memory_block_size: 32 << 20..96 << 20 }, ..default() }
}

/// Everything between the player's hands and the game: menus, who owns the mouse,
/// looking round, and the controller itself. The tests run exactly this.
fn interface(app: &mut App) {
    app.init_state::<Screen>()
        .init_resource::<Session>()
        .init_resource::<player::Focus>()
        .init_resource::<trials::Trials>()
        .init_resource::<trials::Ghosts>()
        .init_resource::<contest::Contest>()
        .init_resource::<missions::Jobs>()
        .init_resource::<races::Racing>()
        .init_resource::<school::School>()
        .init_resource::<board::Board>()
        .init_resource::<icons::Icons>()
        .init_resource::<dlss::Support>()
        .init_resource::<corner::Hidden>()
        .init_resource::<hud::Feed>()
        .init_resource::<hud::Sensed>()
        .init_resource::<hud::ChatBox>()
        .init_resource::<hud::Tips>()
        .init_resource::<sky::Struck>()
        .init_resource::<sky::Stamp>()
        .init_resource::<room::Room>()
        .init_resource::<live_weather::LiveWeather>()
        .init_resource::<menu::Menu>()
        .init_resource::<hand::Hand>()
        .init_resource::<glass::Rising>()
        .init_resource::<loadout_ui::Screen>()
        .init_resource::<debug::Overlay>()
        .init_resource::<city_view::Signals>()
        .init_resource::<debug::ShotIndex>()
        .init_resource::<stash::Nearest>()
        .init_resource::<audio::Pulse>()
        .configure_sets(Update, (Phase::Input, Phase::World, Phase::Camera, Phase::Show, Phase::End).chain())
        .add_systems(PreStartup, room::setup)
        .add_systems(PreStartup, contest::learn)
        .add_systems(Startup, (icons::setup, hud::setup, card::setup, debug::setup, corner::setup).chain())
        .add_systems(Update, debug::real_places.run_if(resource_exists_and_changed::<city_view::CityRes>))
        .add_systems(OnEnter(Screen::Menu), menu::enter_menu)
        .add_systems(OnEnter(Screen::Playing), (menu::enter_game, board::arrive).chain())
        .add_systems(OnExit(Screen::Playing), |mut s: contest::Stage| s.table().clear())
        .add_systems(FixedUpdate, (player::simulate, trials::tick, missions::tick, races::tick, school::tick).chain().run_if(in_state(Screen::Playing)))
        .add_systems(Last, fonts::hold)
        .add_systems(
            Update,
            (
                (hud::scale, fonts::resize, menu::input, (loadout_ui::toggle, loadout_ui::typing, loadout_ui::input, loadout_ui::stage).chain(), hud::chat_input, (corner::toggle, contest::keys, contest::saved_positions_input.run_if(in_state(Screen::Playing)), board::input).chain(), menu::focus, player::look, room::keys, (contest::learn, contest::settle.run_if(in_state(Screen::Playing)), trials::cast).chain(), debug::overlay, debug::automate).chain().in_set(Phase::Input),
                (hud::visibility, corner::signs, corner::pill, (hud::update, hud::mode_sync, hud::slot_icons, gauges::update, hud::labels, hud::door, hud::grapple_lock, (audio::heartbeat, hud::vignette).chain()).run_if(in_state(Screen::Playing)), (menu::build, menu::mark).chain(), (loadout_ui::build, loadout_ui::hover).chain(), (board::build, board::hover).chain(), card::update.run_if(in_state(Screen::Playing))).in_set(Phase::Show),
                (ui::glide, ui::rise).chain().after(Phase::Show).before(Phase::End),
                player::clear_events.in_set(Phase::End),
            ),
        );
}

fn build_city(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mats: Res<CityMaterials>, city: Res<CityRes>, settings: Res<Settings>) {
    city_view::spawn_city(&mut commands, &mut meshes, &mats, &city.city, settings.gameplay.disable_props);
}

/// The sun also lights layer 1, where only the player's own body lives: it
/// casts a shadow without ever blocking the camera.
fn light_layers(mut commands: Commands, sun: Query<Entity, With<sky::Sun>>) {
    for e in &sun {
        commands.entity(e).try_insert(RenderLayers::from_layers(&[0, 1, city_view::SHADES]));
    }
}

fn launch(args: Res<args::Args>, settings: Res<Settings>, mut session: ResMut<Session>) {
    if args.launch != Launch::Menu {
        session.open(args.launch, &args, &settings);
    }
}
