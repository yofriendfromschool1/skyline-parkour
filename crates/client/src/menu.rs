//! Main menu, pause menu and settings. Mouse or keyboard.

use crate::args::{Args, Launch, Settings};
use crate::audio::{Sfx, Sounds, play};
use crate::city_view::CityRes;
use crate::hud::{CYAN, ChatBox, ORANGE, text};
use crate::player::{Focus, MainCamera, Player};
use crate::session::{Screen, Session};
use crate::sky::{NAMES, Skies};
use crate::trials::{self, Trials};
use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PresentMode, PrimaryWindow};
use shared::protocol::{MAX_NAME, format_ms};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Page {
    /// No menu: the game has the mouse.
    #[default]
    Closed,
    Main,
    Pause,
    Settings,
    Courses,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    Solo,
    Host,
    Join,
    Name,
    Address,
    Open(Page),
    Back,
    Quit,
    Resume,
    Leave,
    Course(usize),
    Adjust(Knob),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Knob {
    Sensitivity,
    Fov,
    Volume,
    Shake,
    Vsync,
    Time,
}

#[derive(Resource, Default)]
pub struct Menu {
    pub page: Page,
    selected: usize,
    editing: bool,
    dirty: bool,
    rows: Vec<(Act, String, String)>,
    spin: f32,
}

impl Menu {
    pub fn open(&mut self, page: Page) {
        self.page = page;
        self.selected = 0;
        self.editing = false;
        self.dirty = true;
    }
}

#[derive(Component)]
pub struct MenuRoot;

#[derive(Component)]
pub struct Row(usize);

/// Minus and plus on a setting row.
#[derive(Component)]
pub struct Nudge(usize, f32);

fn rows(page: Page, s: &Settings, session: &Session, city: &CityRes, trials: &Trials, sky: usize) -> Vec<(Act, String, String)> {
    let r = |a: Act, l: &str, v: String| (a, l.to_string(), v);
    let back = r(Act::Back, "Back", String::new());
    match page {
        Page::Closed => vec![],
        Page::Main => vec![
            r(Act::Solo, "Play solo", String::new()),
            r(Act::Host, "Host a game", "UDP 7777".into()),
            r(Act::Join, "Join a game", String::new()),
            r(Act::Address, "Server address", s.address.clone()),
            r(Act::Name, "Your name", s.name.clone()),
            r(Act::Open(Page::Settings), "Settings", String::new()),
            r(Act::Quit, "Quit", String::new()),
        ],
        Page::Pause => vec![
            r(Act::Resume, "Resume", String::new()),
            r(Act::Open(Page::Courses), "Time trials", String::new()),
            r(Act::Open(Page::Settings), "Settings", String::new()),
            r(Act::Leave, "Leave to main menu", session.label.clone()),
            r(Act::Quit, "Quit", String::new()),
        ],
        Page::Courses => {
            let mut v: Vec<_> = city
                .city
                .courses
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    let best = trials.best.get(i).map_or(0, |b| b.ms);
                    let top = session.boards.get(&(i as u8)).and_then(|b| b.first());
                    let mut t = if best > 0 { format!("best {}", format_ms(best)) } else { "no time yet".to_string() };
                    if let Some(top) = top {
                        t += &format!("   server {} {}", top.name, format_ms(top.ms));
                    }
                    (Act::Course(i), c.name.to_string(), t)
                })
                .collect();
            v.push(back);
            v
        }
        Page::Settings => vec![
            r(Act::Adjust(Knob::Sensitivity), "Mouse sensitivity", format!("{:.1}", s.sensitivity)),
            r(Act::Adjust(Knob::Fov), "Field of view", format!("{:.0}", s.fov)),
            r(Act::Adjust(Knob::Volume), "Volume", format!("{:.0}%", s.volume * 100.0)),
            r(Act::Adjust(Knob::Shake), "Camera motion", format!("{:.0}%", s.shake * 100.0)),
            r(Act::Adjust(Knob::Vsync), "Vertical sync", if s.vsync { "On" } else { "Off" }.into()),
            r(Act::Adjust(Knob::Time), "Time of day", NAMES[sky].into()),
            back,
        ],
    }
}

/// Rebuild the panel when something on it changed.
#[allow(clippy::too_many_arguments)]
pub fn build(
    mut commands: Commands,
    mut menu: ResMut<Menu>,
    old: Query<Entity, With<MenuRoot>>,
    settings: Res<Settings>,
    session: Res<Session>,
    city: Res<CityRes>,
    trials: Res<Trials>,
    skies: Res<Skies>,
) {
    let want = rows(menu.page, &settings, &session, &city, &trials, skies.current);
    if want == menu.rows && !menu.dirty {
        return;
    }
    menu.dirty = false;
    menu.rows = want;
    for e in &old {
        commands.entity(e).despawn();
    }
    if menu.page == Page::Closed {
        return;
    }
    let (title, sub) = match menu.page {
        Page::Main => ("SKYLINE", "Rooftop parkour, together"),
        Page::Pause => ("PAUSED", "The city keeps moving"),
        Page::Settings => ("SETTINGS", "Changes apply straight away"),
        _ => ("TIME TRIALS", "Pick one to go to its start line"),
    };
    let problem = session.problem.clone().filter(|_| menu.page == Page::Main);
    let connecting = session.net.is_some() && menu.page == Page::Main;
    commands
        .spawn((
            MenuRoot,
            GlobalZIndex(10),
            Node {
                position_type: PositionType::Absolute,
                width: px(760),
                height: percent(100),
                padding: UiRect::new(px(96), px(40), px(0), px(0)),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.015, 0.035, 0.065, 0.66)),
        ))
        .with_children(|p| {
            p.spawn((Text::new(title), text(104.0, 700, Color::WHITE), Pickable::IGNORE));
            p.spawn((Text::new(sub), text(25.0, 400, Color::srgba(0.85, 0.92, 1.0, 0.8)), Pickable::IGNORE));
            p.spawn(Node { height: px(34), ..default() });
            for (i, (act, label, value)) in menu.rows.iter().enumerate() {
                let on = i == menu.selected;
                p.spawn((
                    Row(i),
                    Hovered(false),
                    Node {
                        width: px(600),
                        height: px(56),
                        padding: UiRect::horizontal(px(18)),
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::SpaceBetween,
                        border: UiRect::left(px(5)),
                        ..default()
                    },
                    BorderColor::all(if on { ORANGE } else { Color::NONE }),
                    BackgroundColor(if on { Color::srgba(1.0, 1.0, 1.0, 0.09) } else { Color::NONE }),
                ))
                .with_children(|p| {
                    let c = if on { Color::WHITE } else { Color::srgba(0.90, 0.94, 1.0, 0.86) };
                    p.spawn((Text::new(label), text(31.0, 600, c), Pickable::IGNORE));
                    if let Act::Adjust(_) = act {
                        p.spawn((Node { align_items: AlignItems::Center, column_gap: px(14), ..default() }, Pickable::IGNORE)).with_children(|p| {
                            for (d, sign) in [(-1.0, "-"), (1.0, "+")] {
                                if d > 0.0 {
                                    p.spawn((Node { width: px(130), justify_content: JustifyContent::Center, ..default() }, Pickable::IGNORE))
                                        .with_child((Text::new(value), text(25.0, 500, CYAN), Pickable::IGNORE));
                                }
                                p.spawn((
                                    Nudge(i, d),
                                    Hovered(false),
                                    Node { width: px(38), height: px(38), align_items: AlignItems::Center, justify_content: JustifyContent::Center, border_radius: BorderRadius::all(px(5)), ..default() },
                                    BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.13)),
                                ))
                                .with_child((Text::new(sign), text(27.0, 700, Color::WHITE), Pickable::IGNORE));
                            }
                        });
                    } else {
                        let edit = on && menu.editing;
                        let v = if edit { format!("{value}_") } else { value.clone() };
                        p.spawn((Text::new(v), text(21.0, 500, if edit { ORANGE } else { CYAN }), Pickable::IGNORE));
                    }
                });
            }
            p.spawn(Node { height: px(22), ..default() });
            let (note, color) = match (problem, connecting) {
                (Some(e), _) => (e, Color::srgb(1.0, 0.5, 0.4)),
                (None, true) => (format!("Connecting to {}...", session.label), CYAN),
                _ => ("Arrow keys and Enter, or the mouse".into(), Color::srgba(0.85, 0.92, 1.0, 0.5)),
            };
            p.spawn((Text::new(note), text(20.0, 500, color), Pickable::IGNORE));
        });
}

#[allow(clippy::too_many_arguments)]
pub fn input(
    mut commands: Commands,
    mut menu: ResMut<Menu>,
    mut keys: MessageReader<KeyboardInput>,
    mouse: Res<ButtonInput<MouseButton>>,
    hovered: Query<(&Row, &Hovered)>,
    nudges: Query<(&Nudge, &Hovered)>,
    mut settings: ResMut<Settings>,
    mut session: ResMut<Session>,
    mut player: ResMut<Player>,
    mut trials: ResMut<Trials>,
    mut skies: ResMut<Skies>,
    (city, args, sounds): (Res<CityRes>, Res<Args>, Res<Sounds>),
    (screen, mut next, mut exit): (Res<State<Screen>>, ResMut<NextState<Screen>>, MessageWriter<AppExit>),
    mut chat: ResMut<ChatBox>,
    mut was_open: Local<bool>,
) {
    let playing = *screen.get() == Screen::Playing;
    if menu.page == Page::Closed {
        for k in keys.read() {
            // Escape first closes the chat box, then opens the menu.
            if k.state == ButtonState::Pressed && k.key_code == KeyCode::Escape && !*was_open && !chat.open && playing {
                menu.open(Page::Pause);
            }
        }
        *was_open = chat.open;
        return;
    }
    chat.open = false;
    let mut act = None;
    let mut nudge = None;
    for (r, h) in &hovered {
        if h.0 {
            if menu.selected != r.0 && !menu.editing {
                menu.selected = r.0;
                menu.dirty = true;
            }
            if mouse.just_pressed(MouseButton::Left) {
                menu.editing = false;
                menu.selected = r.0;
                act = menu.rows.get(r.0).map(|r| r.0);
            }
        }
    }
    for (n, h) in &nudges {
        if h.0 && mouse.just_pressed(MouseButton::Left) {
            nudge = Some((n.0, n.1));
            act = None;
        }
    }
    let count = menu.rows.len().max(1);
    for k in keys.read() {
        if k.state != ButtonState::Pressed {
            continue;
        }
        let current = menu.rows.get(menu.selected).map(|r| r.0);
        if menu.editing {
            let field = match current {
                Some(Act::Name) => Some((&mut settings.name, MAX_NAME)),
                Some(Act::Address) => Some((&mut settings.address, 64)),
                _ => None,
            };
            if let Some((field, max)) = field {
                match &k.logical_key {
                    Key::Enter | Key::Escape | Key::Tab => menu.editing = false,
                    Key::Backspace => {
                        field.pop();
                    }
                    _ => {
                        if let Some(t) = &k.text {
                            for c in t.chars().filter(|c| !c.is_control()) {
                                if field.chars().count() < max {
                                    field.push(c);
                                }
                            }
                        }
                    }
                }
                menu.dirty = true;
            }
            continue;
        }
        match k.key_code {
            KeyCode::ArrowDown => menu.selected = (menu.selected + 1) % count,
            KeyCode::ArrowUp => menu.selected = (menu.selected + count - 1) % count,
            KeyCode::ArrowLeft => nudge = Some((menu.selected, -1.0)),
            KeyCode::ArrowRight => nudge = Some((menu.selected, 1.0)),
            KeyCode::Enter | KeyCode::NumpadEnter if !k.repeat => act = current,
            KeyCode::Escape if !k.repeat => act = Some(Act::Back),
            _ => continue,
        }
        menu.dirty = true;
    }
    if let Some((i, d)) = nudge
        && let Some(Act::Adjust(knob)) = menu.rows.get(i).map(|r| r.0)
    {
        let s = &mut *settings;
        match knob {
            Knob::Sensitivity => s.sensitivity = (s.sensitivity + d * 0.5).clamp(0.5, 40.0),
            Knob::Fov => s.fov = (s.fov + d * 5.0).clamp(60.0, 120.0),
            Knob::Volume => s.volume = ((s.volume + d * 0.1) * 10.0).round().clamp(0.0, 10.0) / 10.0,
            Knob::Shake => s.shake = ((s.shake + d * 0.25) * 4.0).round().clamp(0.0, 6.0) / 4.0,
            Knob::Vsync => s.vsync = !s.vsync,
            Knob::Time => {
                skies.current = (skies.current + if d > 0.0 { 1 } else { 2 }) % 3;
                s.time = skies.current;
            }
        }
        menu.dirty = true;
        play(&mut commands, &sounds, Sfx::Click, s.volume, 1.2);
    }
    let Some(act) = act else { return };
    play(&mut commands, &sounds, Sfx::Click, settings.volume, 1.0);
    let home = if playing { Page::Pause } else { Page::Main };
    match act {
        Act::Solo => session.open(Launch::Solo, &args, &settings),
        Act::Host => session.open(Launch::Host, &args, &settings),
        Act::Join => session.open(Launch::Join, &Args { connect: String::new(), ..args.clone() }, &settings),
        Act::Name | Act::Address => menu.editing = true,
        Act::Open(p) => menu.open(p),
        Act::Back => match (menu.page, playing) {
            (Page::Pause, _) => menu.open(Page::Closed),
            (Page::Main, _) => {}
            _ => menu.open(home),
        },
        Act::Resume => menu.open(Page::Closed),
        Act::Leave => {
            trials.cancel();
            next.set(Screen::Menu);
        }
        Act::Course(i) => {
            trials::go(&mut player, &mut trials, &city.city, i);
            menu.open(Page::Closed);
        }
        Act::Quit => {
            session.close();
            exit.write(AppExit::Success);
        }
        Act::Adjust(_) => {}
    }
    settings.save();
    menu.dirty = true;
}

pub fn enter_menu(mut menu: ResMut<Menu>) {
    menu.open(Page::Main);
}

pub fn enter_game(mut menu: ResMut<Menu>) {
    menu.open(Page::Closed);
}

/// Decide who owns the mouse and keyboard.
pub fn focus(
    menu: Res<Menu>,
    chat: Res<ChatBox>,
    screen: Res<State<Screen>>,
    mut focus: ResMut<Focus>,
    mut cursor: Query<(&mut CursorOptions, &Window), With<PrimaryWindow>>,
    args: Res<Args>,
) {
    let playing = *screen.get() == Screen::Playing && menu.page == Page::Closed;
    let Ok((mut c, w)) = cursor.single_mut() else { return };
    focus.game = playing && !chat.open && w.focused;
    // Automated runs must not steal the mouse from whoever is at the desk.
    let grab = playing && w.focused && args.shot.is_none() && args.bench.is_none();
    if c.visible == grab {
        c.visible = !grab;
        c.grab_mode = if grab { CursorGrabMode::Locked } else { CursorGrabMode::None };
    }
}

pub fn present_mode(settings: Res<Settings>, args: Res<Args>, mut w: Query<&mut Window, With<PrimaryWindow>>) {
    if !settings.is_changed() {
        return;
    }
    let mode = if settings.vsync && args.bench.is_none() { PresentMode::AutoVsync } else { PresentMode::AutoNoVsync };
    if let Ok(mut w) = w.single_mut()
        && w.present_mode != mode
    {
        w.present_mode = mode;
    }
}

/// Slow flight round the Spire behind the main menu.
pub fn backdrop(mut menu: ResMut<Menu>, mut cam: Query<&mut Transform, With<MainCamera>>, args: Res<Args>, time: Res<Time>) {
    if !args.views.is_empty() {
        return;
    }
    menu.spin += time.delta_secs() * 0.022;
    let a = menu.spin + 0.65;
    let r = 330.0 + (menu.spin * 1.7).sin() * 70.0;
    let eye = Vec3::new(a.sin() * r, 118.0 + (menu.spin * 1.3).sin() * 34.0, a.cos() * r);
    for mut t in &mut cam {
        // Look past the Spire so it sits to the right of the menu.
        let side = Vec3::new(a.cos(), 0.0, -a.sin()) * -95.0;
        *t = Transform::from_translation(eye).looking_at(side + Vec3::Y * 92.0, Vec3::Y);
    }
}
