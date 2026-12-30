//! The real interface without a window or a graphics card: Bevy's own layout, text
//! and mouse picking, fed with the messages a window would send. Only for tests.

use crate::args::Args;
use crate::audio::Sounds;
use crate::city_view::CityRes;
use crate::graphics::Quality;
use crate::menu::{Menu, Page};
use crate::player::{MainCamera, Player};
use crate::profile::Profile;
use crate::session::Screen;
use crate::settings::{Preset, Settings};
use crate::sky::Skies;
use bevy::app::PluginGroupBuilder;
use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::mouse::{MouseButtonInput, MouseMotion};
use bevy::prelude::*;
use bevy::render::RenderPlugin;
use bevy::render::settings::WgpuSettings;
use bevy::time::TimeUpdateStrategy;
use bevy::window::{CursorGrabMode, CursorMoved, CursorOptions, PrimaryWindow, WindowEvent, WindowResolution};
use shared::city::{City, District};
use std::time::Duration;

pub struct Game {
    pub app: App,
    window: Entity,
}

/// Everything the game starts with, minus the window, the GPU and the speakers.
fn plugins(size: UVec2) -> PluginGroupBuilder {
    let window = Window { resolution: WindowResolution::new(size.x, size.y), ..default() };
    DefaultPlugins
        .set(WindowPlugin { primary_window: Some(window), ..default() })
        .set(RenderPlugin { render_creation: WgpuSettings { backends: None, ..default() }.into(), ..default() })
        .disable::<bevy::log::LogPlugin>()
        .disable::<bevy::app::TerminalCtrlCHandlerPlugin>()
        .disable::<bevy::winit::WinitPlugin>()
        .disable::<bevy::audio::AudioPlugin>()
        .disable::<bevy::gilrs::GilrsPlugin>()
        .disable::<bevy::render::pipelined_rendering::PipelinedRenderingPlugin>()
}

impl Game {
    /// In a session on the starting roof, with nothing open.
    pub fn playing() -> Self {
        Self::sized(UVec2::new(1600, 900))
    }

    pub fn sized(size: UVec2) -> Self {
        let city = City::generate(shared::DEFAULT_SEED);
        let spawn = city.spawn(District::Starter);
        let mut app = App::new();
        app.add_plugins(plugins(size))
            .add_plugins((crate::laps::LapsPlugin, crate::interface))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
            .insert_resource(Time::<Fixed>::from_hz(shared::SIM_HZ))
            .init_asset::<crate::veil::Veil>()
            .init_resource::<Sounds>()
            .init_resource::<Skies>()
            .init_resource::<Profile>()
            .insert_resource(Settings::default())
            .insert_resource(Args::default())
            .insert_resource(Player::new(spawn.pos, spawn.yaw));
        app.insert_resource(CityRes::new(city));
        app.world_mut().spawn((MainCamera, crate::upscale::Lens, Camera3d::default()));
        // The player's own hands, dressed the way the game does it.
        app.add_systems(Startup, (crate::rig::setup, crate::viewmodel::setup).chain()).add_systems(Update, (crate::viewmodel::dress, crate::player::camera, crate::viewmodel::animate, crate::viewmodel::body, crate::viewmodel::see_through).chain().in_set(crate::Phase::Camera).run_if(in_state(Screen::Playing)));
        app.finish();
        app.cleanup();
        app.world_mut().resource_mut::<NextState<Screen>>().set(Screen::Playing);
        let window = app.world_mut().query_filtered::<Entity, With<PrimaryWindow>>().single(app.world()).unwrap();
        let mut g = Self { app, window };
        g.frames(30);
        g
    }

    /// The whole game as `main` wires it, every plugin and every system in its real
    /// order, playing solo on a server of its own, started from the main menu.
    pub fn whole() -> Self {
        let city = City::generate(shared::DEFAULT_SEED);
        let spawn = city.spawn(District::Starter);
        let mut app = App::new();
        app.add_plugins(plugins(UVec2::new(1600, 900)))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
            .init_asset::<bevy::audio::AudioSource>()
            .insert_resource(Quality::of(Preset::Low))
            .insert_resource(CityRes::new(city))
            .insert_resource(Player::new(spawn.pos, spawn.yaw))
            .insert_resource(Args::default())
            .insert_resource(Settings::default())
            .init_resource::<Profile>()
            .add_plugins(crate::game);
        app.finish();
        app.cleanup();
        let window = app.world_mut().query_filtered::<Entity, With<PrimaryWindow>>().single(app.world()).unwrap();
        let mut g = Self { app, window };
        // The first frames build the whole city. A session begun before them would have
        // used up the client's patience before it had said its first word.
        g.frames(10);
        g.click("Play solo");
        g.until("the solo session starts", |w| *w.resource::<State<Screen>>().get() == Screen::Playing);
        g.frames(30);
        g
    }

    /// Frames with real time between them, for what waits on the network.
    pub fn until(&mut self, what: &str, done: impl Fn(&World) -> bool) {
        for _ in 0..3000 {
            self.app.update();
            if done(self.app.world()) {
                return;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        let why = self.app.world().get_resource::<crate::session::Session>().and_then(|s| s.problem.clone());
        panic!("waited in vain: {what} (the session says: {why:?})");
    }

    pub fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.app.update();
        }
    }

    pub fn player(&self) -> &Player {
        self.app.world().resource()
    }
    pub fn settings(&self) -> &Settings {
        self.app.world().resource()
    }
    pub fn camera(&mut self) -> Transform {
        *self.app.world_mut().query_filtered::<&Transform, With<MainCamera>>().single(self.app.world()).unwrap()
    }
    pub fn page(&self) -> Page {
        self.app.world().resource::<Menu>().page
    }

    /// Whether the mouse pointer is free and visible, as opposed to steering.
    pub fn pointer_free(&mut self) -> bool {
        let c = self.app.world().entity(self.window).get::<CursorOptions>().unwrap();
        assert_eq!(c.visible, c.grab_mode == CursorGrabMode::None, "half locked: {c:?}");
        c.visible
    }

    pub fn pointer_at(&self) -> Option<Vec2> {
        self.app.world().entity(self.window).get::<Window>().unwrap().cursor_position()
    }

    // --- input, as a window reports it -------------------------------------------

    fn key(&mut self, key_code: KeyCode, state: ButtonState) {
        let logical_key = match key_code {
            KeyCode::Escape => Key::Escape,
            KeyCode::Enter => Key::Enter,
            KeyCode::Tab => Key::Tab,
            other => Key::Character(format!("{other:?}").into()),
        };
        let e = KeyboardInput { key_code, logical_key, state, text: None, repeat: false, window: self.window };
        self.app.world_mut().write_message(e.clone());
        self.app.world_mut().write_message(WindowEvent::from(e));
    }
    fn button(&mut self, button: MouseButton, state: ButtonState) {
        let e = MouseButtonInput { button, state, window: self.window };
        self.app.world_mut().write_message(e);
        self.app.world_mut().write_message(WindowEvent::from(e));
    }
    /// Letters, as a keyboard with this layout sends them.
    pub fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            let e = |state| KeyboardInput { key_code: KeyCode::Unidentified(bevy::input::keyboard::NativeKeyCode::Unidentified), logical_key: Key::Character(c.to_string().into()), state, text: Some(c.to_string().into()), repeat: false, window: self.window };
            for state in [ButtonState::Pressed, ButtonState::Released] {
                self.app.world_mut().write_message(e(state));
            }
            self.frames(1);
        }
    }

    pub fn press(&mut self, k: KeyCode) {
        self.key(k, ButtonState::Pressed);
        self.frames(1);
    }
    pub fn release(&mut self, k: KeyCode) {
        self.key(k, ButtonState::Released);
        self.frames(1);
    }
    pub fn tap(&mut self, k: KeyCode) {
        self.press(k);
        self.release(k);
    }
    /// Down and up within one frame.
    pub fn quick_tap(&mut self, k: KeyCode) {
        self.key(k, ButtonState::Pressed);
        self.key(k, ButtonState::Released);
        self.frames(1);
    }
    pub fn press_mouse(&mut self, b: MouseButton) {
        self.button(b, ButtonState::Pressed);
        self.frames(1);
    }
    pub fn tap_mouse(&mut self, b: MouseButton) {
        self.press_mouse(b);
        self.button(b, ButtonState::Released);
        self.frames(1);
    }
    /// Turn the wheel by this many notches.
    pub fn scroll(&mut self, y: f32) {
        let window = self.window;
        self.app.world_mut().write_message(bevy::input::mouse::MouseWheel { unit: bevy::input::mouse::MouseScrollUnit::Line, x: 0.0, y, window, phase: bevy::input::touch::TouchPhase::Moved });
        self.frames(1);
    }
    /// Vertical field of view of the camera.
    pub fn fov(&mut self) -> f32 {
        match self.app.world_mut().query_filtered::<&Projection, With<MainCamera>>().single(self.app.world()).unwrap() {
            Projection::Perspective(p) => p.fov,
            _ => panic!("no perspective"),
        }
    }
    pub fn look(&mut self, delta: Vec2) {
        self.app.world_mut().write_message(MouseMotion { delta });
        self.frames(1);
    }

    // --- what is on screen --------------------------------------------------------

    /// Middle of a node on screen, in pixels, if it is laid out and visible.
    pub fn place(&self, e: Entity) -> Option<Rect> {
        let w = self.app.world().entity(e);
        let (node, tf) = (w.get::<ComputedNode>()?, w.get::<UiGlobalTransform>()?);
        let shown = w.get::<InheritedVisibility>().is_some_and(|v| v.get());
        (shown && node.size.min_element() > 0.0).then(|| Rect::from_center_size(tf.translation, node.size))
    }

    /// Every visible line of text and where it is.
    pub fn texts(&mut self) -> Vec<(Entity, String, Rect)> {
        // With the pieces of another colour that belong to it.
        let whole = |w: &World, t: &Text, kids: Option<&Children>| kids.into_iter().flatten().filter_map(|k| w.get::<TextSpan>(*k)).fold(t.0.clone(), |s, k| s + &k.0);
        let all: Vec<(Entity, String)> = self.app.world_mut().query::<(Entity, &Text, Option<&Children>)>().iter(self.app.world()).map(|(e, t, k)| (e, whole(self.app.world(), t, k))).collect();
        all.into_iter().filter(|t| !t.1.is_empty()).filter_map(|(e, t)| self.place(e).map(|r| (e, t, r))).collect()
    }

    /// The visible text starting with `what`.
    pub fn find(&mut self, what: &str) -> Rect {
        let all = self.texts();
        let hit = all.iter().find(|t| t.1.starts_with(what));
        hit.unwrap_or_else(|| panic!("no \"{what}\" on screen, only {:?}", all.iter().map(|t| &t.1).collect::<Vec<_>>())).2
    }
    pub fn sees(&mut self, what: &str) -> bool {
        self.texts().iter().any(|t| t.1.contains(what))
    }

    pub fn point_at(&mut self, at: Vec2) {
        let e = CursorMoved { window: self.window, position: at, delta: None };
        self.app.world_mut().write_message(e.clone());
        self.app.world_mut().write_message(WindowEvent::from(e));
        self.app.world_mut().get_mut::<Window>(self.window).unwrap().set_cursor_position(Some(at));
        self.frames(3);
    }
    pub fn click_at(&mut self, at: Vec2, b: MouseButton) {
        self.point_at(at);
        self.tap_mouse(b);
        self.frames(2);
    }
    pub fn click(&mut self, what: &str) {
        let r = self.find(what);
        self.click_at(r.center(), MouseButton::Left);
    }
}
