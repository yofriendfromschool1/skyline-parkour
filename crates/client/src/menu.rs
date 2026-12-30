//! Main menu, pause menu and settings. Mouse or keyboard.

use crate::args::{Args, Launch};
use crate::audio::{Sfx, Sounds, play};
use crate::binds::{Action, Bind, Rebind, SLOTS};
use crate::hud::{ChatBox, text};
use crate::icons::{Icon, Icons};
use crate::ui::{CLEAR, CYAN, DIM, FAINT, GLASS, Glide, HAIR, HOT, Leaf, ONE_LINE, ORANGE, PALE, RED, SNUG, groove, key_cap, micro, rule, switch};
use crate::player::{Focus, MainCamera};
use crate::session::{Screen, Session};
use crate::dlss::Support;
use crate::settings::{DlssQuality, FPS_CAPS, Latency, Lighting, Preset, RESOLUTIONS, Settings, Sync, Thrusters, UpscaleQuality, Upscaling, WindowKind};
use crate::room::{self, Room, name_of};
use crate::settings::DAY_MINUTES;
use crate::board::{Board, Tab};
use crate::trials::Trials;
use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::mouse::MouseButtonInput;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::text::LetterSpacing;
use bevy::window::{CursorGrabMode, CursorOptions, MonitorSelection, PrimaryWindow, WindowMode};
use shared::GameMode;
use shared::climate::{HOURS, Weather};
use shared::movement::{DownshiftMode, VaultControl};
use shared::protocol::MAX_NAME;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Page {
    /// No menu: the game has the mouse.
    #[default]
    Closed,
    Main,
    Pause,
    Settings,
    Gameplay,
    Visuals,
    Camera,
    Keybinds,
    Graphics,
    Sound,
    Environment,
    LiveWeatherConsent,
    SavedPositions,
    /// Tag, Hide & Seek, and Ranked competitive modes.
    Modes,
    /// Trials, missions, races and lessons; see `board.rs`.
    Board,
    Loadout,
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
    SwitchMode,
    Leave,
    /// A page of the board, from the pause menu or from the main one.
    Tab(Tab),
    Adjust(Knob),
    Bind(Action),
    ResetBinds,
    SaveSlot(usize),
    LoadSlot(usize),
    ClearSlot(usize),
    LiveCity,
    LiveApproveCity,
    LiveApproveIp,
    LiveClockOnly,
    LiveDecline,
    LiveRefresh,
    StartTagClassic,
    StartTagInfection,
    StartHideSeekHider,
    StartHideSeekSeeker,
    StartRankedTrial,
    StartRankedTag,
    StartFloorIsLava,
    LeaveActivityMode,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Knob {
    GameMode,
    Downshift,
    Boots,
    Downslam,
    Props,
    Vault,
    Telemetry,
    Timing,
    ShowFps,
    BodyFade,
    ArmsFade,
    OwnBody,
    ThirdPerson,
    Sensitivity,
    InvertY,
    Quickturn,
    Fov,
    FovMax,
    Roll,
    Bob,
    Shake,
    Time,
    Cycle,
    DayLength,
    Weather,
    LiveSync,
    LiveIpGeo,
    Preset,
    Window,
    Resolution,
    Sync,
    LowLatency,
    FrameWarp,
    Lighting,
    Upscaling,
    UpscaleQuality,
    RayReconstruction,
    FpsCap,
    Master,
    Wind,
    Sfx,
    Radio,
    IceAxe,
    HoldWallrun,
    Thrusters,
}

/// One line of a page: what it does, its name, and up to two values.
#[derive(Clone, Debug, PartialEq)]
struct Entry {
    act: Act,
    label: String,
    values: Vec<String>,
}

#[derive(Resource, Default)]
pub struct Menu {
    pub page: Page,
    /// Keybinds can be reached two ways; this is the way back.
    from: Page,
    selected: usize,
    editing: bool,
    /// Waiting for the next key or button for this action and slot.
    capture: Option<(Action, usize)>,
    note: Option<String>,
    dirty: bool,
    rows: Vec<Entry>,
    spin: f32,
}

impl Menu {
    /// The line the cursor is on.
    pub fn at(&self) -> usize {
        self.selected
    }

    pub fn open(&mut self, page: Page) {
        self.from = self.page;
        self.page = page;
        self.selected = 0;
        self.editing = false;
        self.capture = None;
        self.note = None;
        self.dirty = true;
    }
}

#[derive(Component)]
pub struct MenuRoot;

/// The name on row `0`, lit while it is chosen.
#[derive(Component)]
pub struct Name(usize);

/// The line under the rows: what the choice means, or what just happened.
#[derive(Component)]
pub struct Note;

/// Clickable parts of row `0`.
#[derive(Component, Clone, Copy, PartialEq)]
pub struct Hit(usize, Part);

#[derive(Clone, Copy, PartialEq)]
enum Part {
    Row,
    Nudge(f32),
    Slot(usize),
}

fn knob_value(k: Knob, s: &Settings, room: &Room) -> String {
    let pct = |v: f32| format!("{:.0}%", v * 100.0);
    let onoff = |b: bool| if b { "On" } else { "Off" }.to_string();
    let [w, h] = s.graphics.resolution;
    match k {
        Knob::GameMode => match s.gameplay.mode {
            GameMode::Legacy => "LEGACY (Classic City)",
            GameMode::Reborn => "REBORN (Glass City)",
        }
        .into(),
        Knob::Downshift => match s.gameplay.downshift_mode {
            DownshiftMode::Legacy => "Legacy (Straight Down)",
            DownshiftMode::New => "New (Forward Boost)",
        }
        .into(),
        Knob::Boots => onoff(s.gameplay.downshift_requires_boots),
        Knob::Downslam => if s.gameplay.allow_downslam { "Enabled" } else { "Disabled" }.into(),
        Knob::Props => onoff(s.gameplay.disable_props),
        Knob::Vault => match s.gameplay.vault_control {
            VaultControl::Toggle => format!("{} Toggle", s.binds.short(Action::VaultSwap)),
            VaultControl::Auto => "Auto".into(),
        },
        Knob::Telemetry => onoff(s.gameplay.telemetry),
        Knob::Timing => onoff(s.visuals.timing),
        Knob::ShowFps => onoff(s.visuals.show_fps),
        Knob::BodyFade => pct(s.visuals.body_transparency),
        Knob::ArmsFade => pct(s.visuals.arms_transparency),
        Knob::OwnBody => onoff(s.visuals.first_person_body),
        Knob::ThirdPerson => if s.visuals.third_person { "Third Person" } else { "First Person" }.into(),
        Knob::Sensitivity => format!("{:.1}", s.controls.sensitivity),
        Knob::InvertY => onoff(s.controls.invert_y),
        Knob::Quickturn => if s.controls.smooth_quickturn { "Smooth" } else { "Instant" }.into(),
        Knob::Fov => format!("{:.0}", s.view.fov),
        Knob::FovMax => format!("{:.0}", s.view.fov_max),
        Knob::Roll => pct(s.view.roll),
        Knob::Bob => pct(s.view.bob),
        Knob::Shake => pct(s.view.shake),
        // What the room has, which in somebody else's is not for us to say.
        Knob::Time => name_of(room.hour),
        Knob::Cycle => onoff(room.climate.now.cycle.is_some()),
        Knob::DayLength => format!("{:.0} min a day", s.environment.day_minutes),
        Knob::Weather => {
            let w = room.climate.now.weather;
            if w == Weather::Dynamic { format!("Dynamic: {}", room.weather().label()) } else { w.label().into() }
        }
        Knob::LiveSync => onoff(s.environment.live_sync),
        Knob::LiveIpGeo => onoff(s.environment.live_ip_geo),
        Knob::Preset => format!("{:?}", s.graphics.preset),
        Knob::Window => format!("{:?}", s.graphics.window),
        Knob::Resolution => if s.graphics.window == WindowKind::Windowed { format!("{w} x {h}") } else { "Native".into() },
        Knob::Sync => s.graphics.sync.label().into(),
        Knob::LowLatency => s.graphics.low_latency.label().into(),
        Knob::FrameWarp => if s.graphics.frame_warp { "On (Native GPU)" } else { "Off" }.into(),
        Knob::Lighting => s.graphics.lighting.label().into(),
        Knob::Upscaling => s.graphics.upscaling.label().into(),
        Knob::UpscaleQuality => match s.graphics.upscaling {
            Upscaling::Off => "Native (100%)",
            Upscaling::Fsr => s.graphics.upscale_quality.label(),
            Upscaling::Dlss => s.graphics.dlss_quality.label(),
        }
        .into(),
        Knob::RayReconstruction => onoff(s.graphics.ray_reconstruction),
        Knob::FpsCap => if s.graphics.fps_cap == 0 { "None".into() } else { s.graphics.fps_cap.to_string() },
        Knob::Master => pct(s.audio.master),
        Knob::Wind => pct(s.audio.wind),
        Knob::Sfx => pct(s.audio.sfx),
        Knob::Radio => pct(s.audio.radio),
        Knob::IceAxe => if s.gameplay.tap_to_ice_axe { "Tap" } else { "Hold" }.into(),
        Knob::HoldWallrun => onoff(s.gameplay.hold_to_wallrun),
        Knob::Thrusters => match s.gameplay.thrusters_input {
            Thrusters::Original => format!("Original ({} + {})", s.binds.short(Action::Crouch), s.binds.short(Action::UpMovement)),
            Thrusters::Dedicated => format!("Key ({} or {})", s.binds.short(Action::UseRightLeg), s.binds.short(Action::Thrusters)),
        },
    }
}

/// Step through a list, starting from whichever entry is closest.
fn cycle<T: Copy + PartialEq>(list: &[T], now: T, d: f32) -> T {
    let i = list.iter().position(|v| *v == now).unwrap_or(0);
    let n = list.len();
    list[if d > 0.0 { (i + 1) % n } else { (i + n - 1) % n }]
}

/// Knobs that turn the sky, for everybody in the room.
fn of_the_sky(k: Knob) -> bool {
    matches!(k, Knob::Time | Knob::Cycle | Knob::DayLength | Knob::Weather)
}

fn turn(k: Knob, s: &mut Settings, room: &Room, d: f32) {
    let step = |v: &mut f32, by: f32| *v = ((*v / by).round() + d) * by;
    match k {
        Knob::GameMode => s.gameplay.mode = cycle(&GameMode::ALL, s.gameplay.mode, d),
        Knob::Downshift => s.gameplay.downshift_mode = cycle(&DownshiftMode::ALL, s.gameplay.downshift_mode, d),
        Knob::Boots => s.gameplay.downshift_requires_boots = !s.gameplay.downshift_requires_boots,
        Knob::Downslam => s.gameplay.allow_downslam = !s.gameplay.allow_downslam,
        Knob::Props => s.gameplay.disable_props = !s.gameplay.disable_props,
        Knob::Vault => s.gameplay.vault_control = cycle(&VaultControl::ALL, s.gameplay.vault_control, d),
        Knob::Telemetry => s.gameplay.telemetry = !s.gameplay.telemetry,
        Knob::Timing => s.visuals.timing = !s.visuals.timing,
        Knob::ShowFps => s.visuals.show_fps = !s.visuals.show_fps,
        Knob::BodyFade => step(&mut s.visuals.body_transparency, 0.1),
        Knob::ArmsFade => step(&mut s.visuals.arms_transparency, 0.1),
        Knob::OwnBody => s.visuals.first_person_body = !s.visuals.first_person_body,
        Knob::ThirdPerson => s.visuals.third_person = !s.visuals.third_person,
        Knob::Sensitivity => step(&mut s.controls.sensitivity, 0.5),
        Knob::InvertY => s.controls.invert_y = !s.controls.invert_y,
        Knob::Quickturn => s.controls.smooth_quickturn = !s.controls.smooth_quickturn,
        Knob::Fov => step(&mut s.view.fov, 5.0),
        Knob::FovMax => step(&mut s.view.fov_max, 5.0),
        Knob::Roll => step(&mut s.view.roll, 0.25),
        Knob::Bob => step(&mut s.view.bob, 0.25),
        Knob::Shake => step(&mut s.view.shake, 0.25),
        Knob::Time => {
            // On to the next hour with a name, or back to the last.
            let off = |h: f32| if d > 0.0 { (h - room.hour - 0.25).rem_euclid(24.0) } else { (room.hour - h - 0.25).rem_euclid(24.0) };
            s.environment.hour = HOURS.iter().map(|h| h.1).min_by(|a, b| off(*a).total_cmp(&off(*b))).unwrap_or(13.0);
        }
        Knob::Cycle => {}
        Knob::DayLength => s.environment.day_minutes = cycle(&DAY_MINUTES, s.environment.day_minutes, d),
        Knob::Weather => s.environment.weather = cycle(&Weather::ALL, room.climate.now.weather, d),
        Knob::LiveSync => s.environment.live_sync = !s.environment.live_sync,
        Knob::LiveIpGeo => {
            s.environment.live_ip_geo = !s.environment.live_ip_geo;
            if s.environment.live_ip_geo {
                s.environment.live_lat = None;
                s.environment.live_lon = None;
            }
        }
        Knob::Preset => s.graphics.preset = cycle(&Preset::ALL, s.graphics.preset, d),
        Knob::Window => s.graphics.window = cycle(&[WindowKind::Borderless, WindowKind::Windowed], s.graphics.window, d),
        Knob::Resolution => s.graphics.resolution = cycle(&RESOLUTIONS, s.graphics.resolution, d),
        Knob::Sync => s.graphics.sync = cycle(&Sync::ALL, s.graphics.sync, d),
        Knob::LowLatency => s.graphics.low_latency = cycle(&Latency::ALL, s.graphics.low_latency, d),
        Knob::FrameWarp => s.graphics.frame_warp = !s.graphics.frame_warp,
        Knob::Lighting => s.graphics.lighting = cycle(&Lighting::ALL, s.graphics.lighting, d),
        Knob::Upscaling => s.graphics.upscaling = cycle(&Upscaling::ALL, s.graphics.upscaling, d),
        // Off is off, whatever is pressed below it.
        Knob::UpscaleQuality if s.graphics.upscaling == Upscaling::Off => {}
        Knob::UpscaleQuality if s.graphics.upscaling == Upscaling::Dlss => s.graphics.dlss_quality = cycle(&DlssQuality::ALL, s.graphics.dlss_quality, d),
        Knob::UpscaleQuality => s.graphics.upscale_quality = cycle(&UpscaleQuality::ALL, s.graphics.upscale_quality, d),
        Knob::RayReconstruction => s.graphics.ray_reconstruction = !s.graphics.ray_reconstruction,
        Knob::FpsCap => s.graphics.fps_cap = cycle(&FPS_CAPS, s.graphics.fps_cap, d),
        Knob::Master => step(&mut s.audio.master, 0.1),
        Knob::Wind => step(&mut s.audio.wind, 0.1),
        Knob::Sfx => step(&mut s.audio.sfx, 0.1),
        Knob::Radio => step(&mut s.audio.radio, 0.1),
        Knob::IceAxe => s.gameplay.tap_to_ice_axe = !s.gameplay.tap_to_ice_axe,
        Knob::HoldWallrun => s.gameplay.hold_to_wallrun = !s.gameplay.hold_to_wallrun,
        Knob::Thrusters => s.gameplay.thrusters_input = cycle(&Thrusters::ALL, s.gameplay.thrusters_input, d),
    }
    s.repair();
}

fn rows(page: Page, s: &Settings, session: &Session, room: &Room, profile: &crate::profile::Profile, city: &crate::city_view::CityRes, live: &crate::live_weather::LiveWeather) -> Vec<Entry> {
    let r = |act: Act, label: &str, v: &str| Entry { act, label: label.into(), values: if v.is_empty() { vec![] } else { vec![v.into()] } };
    let k = |k: Knob, label: &str| Entry { act: Act::Adjust(k), label: label.into(), values: vec![knob_value(k, s, room)] };
    let back = r(Act::Back, "Back", "");
    match page {
        Page::Closed | Page::Loadout | Page::Board => vec![],
        Page::Main => vec![
            k(Knob::GameMode, "Game Mode"),
            r(Act::Solo, "Play solo", s.gameplay.mode.label()),
            r(Act::Open(Page::Modes), "Play Modes", "Lava / Tag / H&S / Ranked"),
            if city.city.is_lava_map {
                r(Act::LeaveActivityMode, "Leave Floor Is Lava", "Return to Free Roam")
            } else {
                r(Act::StartFloorIsLava, "Floor Is Lava", "Street to 285m Summit")
            },
            r(Act::Tab(Tab::Lessons), "Tutorials", "three stages"),
            r(Act::Host, "Host a game", "UDP 7777"),
            r(Act::Join, "Join a game", ""),
            r(Act::Address, "Server address", &s.player.server),
            r(Act::Name, "Your name", &s.player.name),
            r(Act::Open(Page::Settings), "Settings", ""),
            r(Act::Quit, "Quit", ""),
        ],
        Page::Pause => vec![
            r(Act::Resume, "Resume", ""),
            r(Act::SwitchMode, "Switch Mode", &format!("{} -> {}", s.gameplay.mode.label(), s.gameplay.mode.toggle().label())),
            r(Act::Open(Page::Modes), "Play Modes", "Lava / Tag / H&S / Ranked"),
            if city.city.is_lava_map {
                r(Act::LeaveActivityMode, "Leave Floor Is Lava", "Return to Free Roam")
            } else {
                r(Act::StartFloorIsLava, "Floor Is Lava", "Street to 285m Summit")
            },
            r(Act::Tab(Tab::Trials), "Time trials", s.binds.short(Action::TrialBoard)),
            r(Act::Tab(Tab::Missions), "Missions", s.binds.short(Action::MissionBoard)),
            r(Act::Tab(Tab::Races), "Races", s.binds.short(Action::RaceBoard)),
            r(Act::Tab(Tab::Lessons), "Tutorials", ""),
            r(Act::Open(Page::Loadout), if s.gameplay.mode == GameMode::Reborn { "Reborn Kit" } else { "Gear & Gloves" }, s.binds.short(Action::Loadout)),
            r(Act::Open(Page::SavedPositions), "Saved Positions", &format!("{} / {}", s.binds.short(Action::SavePosition), s.binds.short(Action::LoadPosition))),
            r(Act::Open(Page::Keybinds), "Keybinds", ""),
            r(Act::Open(Page::Settings), "Settings", ""),
            r(Act::Leave, "Leave to main menu", &session.label),
            r(Act::Quit, "Quit", ""),
        ],
        Page::Settings => vec![
            r(Act::Open(Page::Keybinds), "Keybinds", ""),
            r(Act::Open(Page::Gameplay), "Gameplay", &format!("Downshift: {}", s.gameplay.downshift_mode.label())),
            r(Act::Open(Page::Visuals), "Visuals", &format!("{} person", if s.visuals.third_person { "Third" } else { "First" })),
            r(Act::Open(Page::Camera), "Mouse and camera", ""),
            r(Act::Open(Page::Graphics), "Graphics", &format!("{:?}", s.graphics.preset)),
            r(Act::Open(Page::Environment), "Environment", room.weather().label()),
            r(Act::Open(Page::Sound), "Sound", ""),
            back,
        ],
        Page::Gameplay => {
            let mut v = Vec::new();
            if s.gameplay.mode == GameMode::Legacy {
                v.push(k(Knob::Vault, "Vault control"));
                v.push(k(Knob::Downshift, "Downshift mode"));
                v.push(k(Knob::Boots, "Downshift needs boots"));
                v.push(k(Knob::Downslam, "Allow downslam"));
                v.push(k(Knob::HoldWallrun, "Hold to wallrun"));
                v.push(k(Knob::Thrusters, "Thrusters input"));
                v.push(k(Knob::IceAxe, "Tap to Ice Axe"));
            }
            v.push(k(Knob::Quickturn, "Quickturn"));
            v.push(k(Knob::Timing, "Timing readouts (ms)"));
            v.push(k(Knob::Telemetry, "Debug telemetry"));
            v.push(k(Knob::Props, "Disable props"));
            v.push(back);
            v
        }
        Page::Visuals => vec![
            k(Knob::ThirdPerson, "Camera"),
            k(Knob::OwnBody, "First-person body"),
            k(Knob::BodyFade, "Body transparency"),
            k(Knob::ArmsFade, "Arms & gear"),
            back,
        ],
        Page::Camera => vec![
            k(Knob::Sensitivity, "Mouse sensitivity"),
            k(Knob::InvertY, "Invert vertical look"),
            k(Knob::Fov, "Field of view"),
            k(Knob::FovMax, "Field of view at speed"),
            k(Knob::Roll, "Camera lean"),
            k(Knob::Bob, "Camera bob"),
            k(Knob::Shake, "Landing shake"),
            back,
        ],
        Page::Graphics => vec![
            k(Knob::Preset, "Quality"),
            k(Knob::Lighting, "Lighting mode"),
            k(Knob::Upscaling, "Upscaling"),
            k(Knob::UpscaleQuality, "Upscaling quality"),
            k(Knob::RayReconstruction, "Ray reconstruction"),
            k(Knob::Window, "Window"),
            k(Knob::Resolution, "Resolution"),
            k(Knob::Sync, "Display sync"),
            k(Knob::LowLatency, "Low latency mode"),
            k(Knob::FrameWarp, "Frame Warp"),
            k(Knob::FpsCap, "Frame rate limit"),
            k(Knob::ShowFps, "Show FPS & Delay (ms)"),
            back,
        ],
        Page::Environment => {
            let mut v = vec![
                k(Knob::Time, "Time of day"),
                k(Knob::Cycle, "Day/Night cycle"),
                k(Knob::DayLength, "Cycle speed"),
                k(Knob::Weather, "Weather"),
                k(Knob::LiveSync, "Sync Real-World Time & Weather"),
            ];
            if s.environment.live_sync {
                v.push(r(Act::LiveCity, "City / ZIP (manual)", &s.environment.live_city_query));
                v.push(k(Knob::LiveIpGeo, "Approximate IP city detection"));
                v.push(r(Act::LiveRefresh, "Refresh live weather now", &live.readout()));
            } else {
                v.push(r(Act::Open(Page::LiveWeatherConsent), "Live Sync privacy & permission...", ""));
            }
            v.push(back);
            v
        }
        Page::LiveWeatherConsent => vec![
            r(Act::LiveCity, "City / ZIP (recommended)", &s.environment.live_city_query),
            r(Act::LiveApproveCity, "Allow HTTPS Weather (City / ZIP)", "Open-Meteo"),
            r(Act::LiveApproveIp, "Allow Approximate IP City + Weather", "Opt-in HTTPS"),
            r(Act::LiveClockOnly, "Use Local System Clock Only", "100% Offline"),
            r(Act::LiveDecline, "Decline / Keep Off", ""),
        ],
        Page::Modes => {
            let tier = profile.data.ranked.tier(city.city.mode);
            let elo = profile.data.ranked.elo(city.city.mode);
            let lwins = profile.data.lava.wins(city.city.mode);
            let lbest = profile.data.lava.best_ms(city.city.mode);
            let lava_sub = if lwins > 0 && lbest > 0 {
                format!("{lwins} wins  |  best {:.1}s", lbest as f32 / 1000.0)
            } else {
                "Street to 285m Summit  |  Rising Magma".into()
            };
            vec![
                r(Act::StartFloorIsLava, "Floor Is Lava", &lava_sub),
                r(Act::StartTagClassic, "Tag — Classic", "3:00  |  1.5s immunity"),
                r(Act::StartTagInfection, "Tag — Infection", "3:00  |  convert runners"),
                r(Act::StartHideSeekHider, "Hide & Seek — Hider", "30s hide  |  3:30 seek"),
                r(Act::StartHideSeekSeeker, "Hide & Seek — Seeker", "30s veil  |  35s pulse"),
                r(Act::StartRankedTrial, "Ranked — Solo Trial", &format!("{} ({elo} ELO)", tier.label())),
                r(Act::StartRankedTag, "Ranked — Tag Match", "Fair-play locked"),
                r(Act::LeaveActivityMode, "Return to Free Roam", ""),
                back,
            ]
        }
        Page::SavedPositions => {
            let key = shared::progress::saved_key(city.city.mode, city.city.seed);
            let slots = profile.data.saved_positions.get(&key);
            let active = slots.map_or(0, |st| st.active);
            let mut v = Vec::with_capacity(shared::saved_pos::SAVE_SLOTS + 2);
            v.push(r(
                Act::SaveSlot(active),
                &format!("Save to Active Slot {}", active + 1),
                &format!("[{}] 0.5s grounded", s.binds.short(Action::SavePosition)),
            ));
            for i in 0..shared::saved_pos::SAVE_SLOTS {
                let mark = if i == active { " [ACTIVE]" } else { "" };
                let val = match slots.and_then(|st| st.get(i)) {
                    Some(sp) => format!("({:.0}, {:.0}, {:.0})  [Load / \u{2190}Save / \u{2192}Clear]", sp.pos.x, sp.pos.y, sp.pos.z),
                    None => "Empty  [\u{2190}Save]".into(),
                };
                v.push(Entry {
                    act: Act::LoadSlot(i),
                    label: format!("Slot {}{mark}", i + 1),
                    values: vec![val],
                });
            }
            v.push(back);
            v
        }
        Page::Sound => vec![k(Knob::Master, "Master volume"), k(Knob::Wind, "Wind"), k(Knob::Sfx, "Effects"), k(Knob::Radio, "Pocket radio"), back],
        Page::Keybinds => {
            let mut v: Vec<Entry> = Action::ALL
                .iter()
                .map(|a| Entry {
                    act: Act::Bind(*a),
                    label: a.label().into(),
                    values: (0..SLOTS).map(|i| s.binds.get(*a).get(i).map_or(String::new(), |b| b.name().to_string())).collect(),
                })
                .collect();
            v.push(r(Act::ResetBinds, "Reset to Legacy Defaults", ""));
            v.push(back);
            v
        }
    }
}

/// The picture that goes with a row that leads somewhere.
fn emblem(act: Act) -> Option<Icon> {
    Some(match act {
        Act::Solo | Act::Resume => Icon::Play,
        Act::SwitchMode | Act::Adjust(Knob::GameMode) => Icon::Globe,
        Act::Host => Icon::Globe,
        Act::Join => Icon::Link,
        Act::Name => Icon::Person,
        Act::Address => Icon::Globe,
        Act::Quit => Icon::Power,
        Act::Leave => Icon::Door,
        Act::Back => Icon::Back,
        Act::Tab(t) => t.icon(),
        // Every row of these two lists has one, or the labels do not stand in line.
        Act::Open(Page::Modes) => Icon::Medal,
        Act::StartFloorIsLava => Icon::Flame,
        Act::LeaveActivityMode => Icon::Back,
        Act::StartTagClassic | Act::StartTagInfection => Icon::Hand,
        Act::StartHideSeekHider => Icon::Ghost,
        Act::StartHideSeekSeeker => Icon::Eye,
        Act::StartRankedTrial => Icon::Watch,
        Act::StartRankedTag => Icon::Medal,
        Act::Open(Page::Settings) => Icon::Cog,
        Act::Open(Page::Keybinds) | Act::ResetBinds => Icon::Keys,
        Act::Open(Page::Loadout) => Icon::Glove,
        Act::Open(Page::Gameplay) => Icon::Ghost,
        Act::Open(Page::Visuals) => Icon::Eye,
        Act::Open(Page::Camera) => Icon::Mouse,
        Act::Open(Page::Graphics) => Icon::Monitor,
        Act::Open(Page::Environment) | Act::LiveRefresh | Act::LiveApproveCity | Act::LiveApproveIp => Icon::Cloud,
        Act::Open(Page::LiveWeatherConsent) | Act::LiveClockOnly | Act::LiveDecline => Icon::Globe,
        Act::LiveCity => Icon::Person,
        Act::Open(Page::SavedPositions) | Act::SaveSlot(_) | Act::LoadSlot(_) | Act::ClearSlot(_) => Icon::Door,
        Act::Open(Page::Sound) => Icon::Speaker,
        _ => return None,
    })
}

/// How a value is best shown besides its words: as a switch, or as a share of all there is.
enum Dial {
    Words,
    Switch(bool),
    Share(f32),
}

fn dial(k: Knob, s: &Settings, room: &Room) -> Dial {
    match k {
        Knob::Boots => Dial::Switch(s.gameplay.downshift_requires_boots),
        Knob::Downslam => Dial::Switch(s.gameplay.allow_downslam),
        Knob::Props => Dial::Switch(s.gameplay.disable_props),
        Knob::Telemetry => Dial::Switch(s.gameplay.telemetry),
        Knob::HoldWallrun => Dial::Switch(s.gameplay.hold_to_wallrun),
        Knob::Timing => Dial::Switch(s.visuals.timing),
        Knob::ShowFps => Dial::Switch(s.visuals.show_fps),
        Knob::OwnBody => Dial::Switch(s.visuals.first_person_body),
        Knob::InvertY => Dial::Switch(s.controls.invert_y),
        Knob::RayReconstruction => Dial::Switch(s.graphics.ray_reconstruction),
        Knob::FrameWarp => Dial::Switch(s.graphics.frame_warp),
        Knob::Cycle => Dial::Switch(room.climate.now.cycle.is_some()),
        Knob::LiveSync => Dial::Switch(s.environment.live_sync),
        Knob::LiveIpGeo => Dial::Switch(s.environment.live_ip_geo),
        Knob::BodyFade => Dial::Share(s.visuals.body_transparency),
        Knob::ArmsFade => Dial::Share(s.visuals.arms_transparency),
        Knob::Master => Dial::Share(s.audio.master),
        Knob::Wind => Dial::Share(s.audio.wind),
        Knob::Sfx => Dial::Share(s.audio.sfx),
        Knob::Radio => Dial::Share(s.audio.radio),
        Knob::Roll => Dial::Share(s.view.roll / 2.0),
        Knob::Bob => Dial::Share(s.view.bob / 2.0),
        Knob::Shake => Dial::Share(s.view.shake / 2.0),
        Knob::Fov => Dial::Share((s.view.fov - 60.0) / 60.0),
        Knob::FovMax => Dial::Share((s.view.fov_max - 60.0) / 70.0),
        Knob::Sensitivity => Dial::Share(s.controls.sensitivity / 10.0),
        _ => Dial::Words,
    }
}

/// Sizes that a page is laid out with. Long ones are tighter.
#[derive(Clone, Copy)]
struct Fit {
    row: f32,
    ink: f32,
    wide: f32,
}

/// Rebuild the panel when something on it changed.
pub fn build(
    mut commands: Commands,
    mut menu: ResMut<Menu>,
    old: Query<Entity, With<MenuRoot>>,
    settings: Res<Settings>,
    session: Res<Session>,
    (room, icons, profile, city, live): (Res<Room>, Res<Icons>, Res<crate::profile::Profile>, Res<crate::city_view::CityRes>, Res<crate::live_weather::LiveWeather>),
) {
    let want = rows(menu.page, &settings, &session, &room, &profile, &city, &live);
    if want == menu.rows && !menu.dirty {
        return;
    }
    menu.dirty = false;
    menu.rows = want;
    for e in &old {
        commands.entity(e).try_despawn();
    }
    if matches!(menu.page, Page::Closed | Page::Loadout | Page::Board) {
        return;
    }
    let (title, sub) = match menu.page {
        Page::Main => ("SKYLINE", settings.gameplay.mode.subtitle()),
        Page::Pause => ("PAUSED", settings.gameplay.mode.subtitle()),
        Page::Settings => ("SETTINGS", "Saved to config/settings.toml"),
        Page::Gameplay => ("GAMEPLAY", "Changes apply straight away"),
        Page::Visuals => ("VISUALS", "Your own runner, as you see it"),
        Page::Camera => ("CAMERA", "Changes apply straight away"),
        Page::Graphics => ("GRAPHICS", "Changes apply straight away"),
        Page::Sound => ("SOUND", "Changes apply straight away"),
        Page::Environment => ("ENVIRONMENT", "One sky for everybody in the room"),
        Page::LiveWeatherConsent => ("LIVE WEATHER SYNC", "Local clock offline + optional HTTPS Open-Meteo weather (zero requests if declined)"),
        Page::Modes => ("PLAY MODES", "Floor Is Lava, Tag, Hide & Seek and Ranked, against bots or friends"),
        Page::SavedPositions => ("SAVED POSITIONS", "5 slots per mode & seed (stand grounded 0.5 s to save)"),
        Page::Keybinds => ("KEYBINDS", "Click a slot, then press a key or mouse button. Right click clears it"),
        Page::Closed | Page::Loadout | Page::Board => ("", ""),
    };
    let binds = menu.page == Page::Keybinds;
    let main = menu.page == Page::Main;
    // Keys stand in two columns: all of them are on the page, and none of them cramped.
    let fit = if binds { Fit { row: 43.0, ink: 18.5, wide: 790.0 } } else { Fit { row: 52.0, ink: 23.0, wide: 740.0 } };
    let whole = if binds { fit.wide * 2.0 + 56.0 } else { fit.wide };
    commands
        .spawn((
            MenuRoot,
            Leaf(Vec2::new(-34.0, 0.0)),
            GlobalZIndex(10),
            Node {
                position_type: PositionType::Absolute,
                // Its rim shows on the right only.
                left: px(-46),
                top: px(-14),
                bottom: px(-14),
                width: px(whole + 176.0),
                padding: UiRect::new(px(118), px(58), px(14), px(14)),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                ..default()
            },
            MaterialNode(crate::glass::PAGE),
            BoxShadow::new(Color::srgba(0.0, 0.0, 0.0, 0.45), px(12), px(0), px(0), px(60)),
        ))
        .with_children(|p| {
            // --- the head ---
            let accent = if settings.gameplay.mode == GameMode::Reborn { crate::ui::REBORN_CRIMSON } else { ORANGE };
            let accent_alt = if settings.gameplay.mode == GameMode::Reborn { crate::ui::REBORN_CYAN } else { ORANGE.mix(&Color::WHITE, 0.18) };
            p.spawn((Node { margin: UiRect::left(px(20)), column_gap: px(12), align_items: AlignItems::Center, ..default() }, Pickable::IGNORE)).with_children(|p| {
                p.spawn((Node { width: px(if settings.gameplay.mode == GameMode::Reborn { 42.0 } else { 34.0 }), height: px(3), border_radius: BorderRadius::MAX, ..default() }, BackgroundColor(accent), Pickable::IGNORE));
                let over = match menu.page {
                    Page::Main => if settings.gameplay.mode == GameMode::Reborn { "REBORN  //  GLASS CITY".to_string() } else { "FREE RUNNING".to_string() },
                    Page::Pause => session.label.to_uppercase(),
                    Page::Settings => "OPTIONS".into(),
                    Page::Modes => "PLAY".into(),
                    Page::SavedPositions => "PRACTICE".into(),
                    _ => "OPTIONS  /  SETTINGS".into(),
                };
                p.spawn((Text::new(over), micro(14.0, accent_alt)));
            });
            let big = if main { 104.0 } else if binds { 50.0 } else { 62.0 };
            p.spawn((Text::new(title), text(big, 700, PALE), LetterSpacing::Px(if main { 7.0 } else { 1.5 }), Node { margin: UiRect::new(px(17), px(0), px(if main { -6.0 } else { 0.0 }), px(0)), ..default() }, ONE_LINE, Pickable::IGNORE));
            p.spawn((Text::new(sub), text(if binds { 17.0 } else { 20.0 }, 400, DIM), Node { margin: UiRect::left(px(20)), ..default() }, Pickable::IGNORE));
            p.spawn((rule(false), Pickable::IGNORE)).try_insert(Node { height: px(1), width: px(whole), margin: UiRect::vertical(px(if binds { 14 } else { 24 })), ..default() });
            // --- the rows ---
            if binds {
                let last = menu.rows.len() - 2;
                let half = last.div_ceil(2);
                p.spawn((Node { column_gap: px(56), ..default() }, Pickable::IGNORE)).with_children(|p| {
                    for part in [0..half, half..last] {
                        p.spawn((Node { flex_direction: FlexDirection::Column, ..default() }, Pickable::IGNORE)).with_children(|p| part.for_each(|i| line(p, i, &menu, fit, &settings, &room, &icons)));
                    }
                });
                p.spawn((Node { column_gap: px(56), margin: UiRect::top(px(12)), ..default() }, Pickable::IGNORE)).with_children(|p| (last..last + 2).for_each(|i| line(p, i, &menu, fit, &settings, &room, &icons)));
            } else {
                (0..menu.rows.len()).for_each(|i| line(p, i, &menu, fit, &settings, &room, &icons));
            }
            p.spawn((rule(false), Pickable::IGNORE)).try_insert(Node { height: px(1), width: px(whole), margin: UiRect::new(px(0), px(0), px(if binds { 14 } else { 22 }), px(16)), ..default() });
            // Always as high as its longest text: a page that grew and shrank with it would
            // slide away under the pointer.
            p.spawn((Node { width: px(fit.wide), height: px(if binds { 26 } else { 52 }), padding: UiRect::left(px(20)), align_items: AlignItems::Start, ..default() }, Pickable::IGNORE)).with_child((Note, Text::default(), text(18.0, 400, DIM), Pickable::IGNORE));
            p.spawn((Node { margin: UiRect::new(px(20), px(0), px(12), px(0)), column_gap: px(26), align_items: AlignItems::Center, ..default() }, Pickable::IGNORE)).with_children(|p| {
                for (keys, what) in [(&["\u{2191}", "\u{2193}"][..], "SELECT"), (&["\u{2190}", "\u{2192}"][..], "CHANGE"), (&["Enter"][..], "OPEN"), (&["Esc"][..], "BACK")] {
                    p.spawn((Node { column_gap: px(5), align_items: AlignItems::Center, ..default() }, Pickable::IGNORE)).with_children(|p| {
                        keys.iter().for_each(|k| key_cap(p, k, 13.0, DIM));
                        p.spawn((Text::new(what), micro(12.0, FAINT))).try_insert(Node { margin: UiRect::left(px(5)), ..default() });
                    });
                }
            });
        });
}

/// One row of a page.
fn line(p: &mut ChildSpawnerCommands, i: usize, menu: &Menu, fit: Fit, settings: &Settings, room: &Room, icons: &Icons) {
    let row = &menu.rows[i];
    let on = i == menu.selected;
    let reborn = settings.gameplay.mode == GameMode::Reborn;
    let accent = if reborn { crate::ui::REBORN_CRIMSON } else { ORANGE };
    let (back, edge) = if on {
        (if reborn { crate::ui::REBORN_CYAN.with_alpha(0.11) } else { GLASS.with_alpha(0.115) }, accent)
    } else {
        (CLEAR, accent.with_alpha(0.0))
    };
    p.spawn((
        Hit(i, Part::Row),
        Hovered(false),
        Node {
            width: px(fit.wide),
            height: px(fit.row),
            padding: UiRect::new(px(20), px(if matches!(row.act, Act::Adjust(_) | Act::Bind(_)) { 7 } else { 20 }), px(0), px(0)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            border: UiRect::left(px(3)),
            border_radius: BorderRadius::right(px(SNUG)),
            flex_shrink: 0.0,
            ..default()
        },
        Glide::at(back, edge),
    ))
    .with_children(|p| {
        p.spawn((Node { column_gap: px(16), align_items: AlignItems::Center, ..default() }, Pickable::IGNORE)).with_children(|p| {
            if let Some(e) = emblem(row.act) {
                p.spawn((Emblem(i), icons.at(e, 21.0, if on { ORANGE } else { FAINT })));
            }
            p.spawn((Name(i), Text::new(&row.label), ONE_LINE, text(fit.ink, 500, if on { Color::WHITE } else { DIM }), Pickable::IGNORE));
        });
        match row.act {
            Act::Adjust(k) => {
                // One field with its two arrows.
                p.spawn((Node { width: px(352), height: px(fit.row - 12.0), align_items: AlignItems::Center, justify_content: JustifyContent::SpaceBetween, border: UiRect::all(px(1)), border_radius: BorderRadius::all(px(SNUG)), ..default() }, BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.26)), BorderColor::all(HAIR.with_alpha(0.10)), Pickable::IGNORE)).with_children(|p| {
                    for (d, sign) in [(-1.0, "\u{2039}"), (1.0, "\u{203A}")] {
                        if d > 0.0 {
                            p.spawn((Node { flex_grow: 1.0, flex_direction: FlexDirection::Column, align_items: AlignItems::Center, justify_content: JustifyContent::Center, row_gap: px(4), ..default() }, Pickable::IGNORE)).with_children(|p| {
                                let word = |p: &mut ChildSpawnerCommands| {
                                    p.spawn((Text::new(&row.values[0]), ONE_LINE, text(18.5, 600, PALE), Pickable::IGNORE));
                                };
                                match dial(k, settings, room) {
                                    Dial::Words => word(p),
                                    Dial::Switch(on) => {
                                        p.spawn((Node { column_gap: px(12), align_items: AlignItems::Center, ..default() }, Pickable::IGNORE)).with_children(|p| {
                                            switch(p, on);
                                            p.spawn((Node { width: px(30), ..default() }, Pickable::IGNORE)).with_child((Text::new(&row.values[0]), ONE_LINE, text(18.5, 600, if on { PALE } else { FAINT }), Pickable::IGNORE));
                                        });
                                    }
                                    Dial::Share(v) => {
                                        word(p);
                                        let (node, back) = groove(3.0);
                                        p.spawn((Node { width: px(196), ..node }, back, Pickable::IGNORE)).with_child((Node { width: percent(v.clamp(0.0, 1.0) * 100.0), height: percent(100), border_radius: BorderRadius::MAX, ..default() }, BackgroundColor(ORANGE), Pickable::IGNORE));
                                    }
                                }
                            });
                        }
                        p.spawn((Hit(i, Part::Nudge(d)), Hovered(false), Node { width: px(40), height: percent(100), align_items: AlignItems::Center, justify_content: JustifyContent::Center, border_radius: BorderRadius::all(px(SNUG - 1.0)), ..default() }, Glide::at(CLEAR, CLEAR)))
                            .with_child((Text::new(sign), text(25.0, 500, DIM), Pickable::IGNORE));
                    }
                });
            }
            Act::Bind(a) => {
                p.spawn((Node { column_gap: px(8), ..default() }, Pickable::IGNORE)).with_children(|p| {
                    let empty = row.values.iter().all(String::is_empty);
                    for (slot, v) in row.values.iter().enumerate() {
                        let waiting = menu.capture == Some((a, slot));
                        let (t, c, bg, rim) = if waiting {
                            ("press...".to_string(), Color::WHITE, ORANGE, ORANGE)
                        } else if v.is_empty() {
                            let warn = empty && slot == 0;
                            (if warn { "unbound" } else { "" }.to_string(), RED, Color::srgba(0.0, 0.0, 0.0, 0.20), HAIR.with_alpha(0.07))
                        } else {
                            (v.clone(), PALE, Color::srgba(0.80, 0.90, 1.0, 0.095), HAIR.with_alpha(0.24))
                        };
                        p.spawn((
                            Hit(i, Part::Slot(slot)),
                            Hovered(false),
                            Socket(bg, rim),
                            Node { width: px(136), height: px(fit.row - 11.0), align_items: AlignItems::Center, justify_content: JustifyContent::Center, border: UiRect { bottom: px(if v.is_empty() { 1.0 } else { 2.5 }), ..UiRect::all(px(1)) }, border_radius: BorderRadius::all(px(6)), ..default() },
                            Glide::at(bg, rim),
                        ))
                        .with_child((Text::new(t), ONE_LINE, text(17.0, 600, c), Pickable::IGNORE));
                    }
                });
            }
            Act::Name | Act::Address | Act::LiveCity => {
                let edit = on && menu.editing;
                let v = row.values.first().cloned().unwrap_or_default();
                p.spawn((Node { min_width: px(250), height: px(36), padding: UiRect::horizontal(px(14)), align_items: AlignItems::Center, border: UiRect::all(px(1)), border_radius: BorderRadius::all(px(SNUG)), ..default() }, BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.28)), BorderColor::all(if edit { ORANGE } else { HAIR.with_alpha(0.16) }), Pickable::IGNORE))
                    .with_child((Text::new(if edit { format!("{v}_") } else { v }), ONE_LINE, text(18.5, 600, if edit { ORANGE } else { PALE }), Pickable::IGNORE));
            }
            // Keys as keys, and the rest as words.
            Act::Tab(_) | Act::Open(Page::Loadout) if menu.page == Page::Pause => {
                if let Some(v) = row.values.first() {
                    key_cap(p, v, 15.0, PALE);
                }
            }
            _ => {
                let v = row.values.first().cloned().unwrap_or_default();
                p.spawn((Text::new(v), ONE_LINE, text(18.0, 500, FAINT), Pickable::IGNORE));
            }
        }
    });
}

/// The picture on row `0`.
#[derive(Component)]
pub struct Emblem(usize);

/// What the place for a key looks like while the pointer is elsewhere.
#[derive(Component)]
pub struct Socket(Color, Color);

/// Show which row is chosen, and what it means. The page itself stays as it is.
#[allow(clippy::type_complexity)]
pub fn mark(
    menu: Res<Menu>,
    settings: Res<Settings>,
    session: Res<Session>,
    (able, dlss): (Option<Res<crate::rays::Able>>, Res<Support>),
    mut rows: Query<(&Hit, &Hovered, Option<&Socket>, &mut Glide)>,
    mut names: Query<(&Name, &mut TextColor), Without<Note>>,
    mut emblems: Query<(&Emblem, &mut ImageNode)>,
    mut note: Query<(&mut Text, &mut TextColor), With<Note>>,
) {
    let reborn = settings.gameplay.mode == GameMode::Reborn;
    let accent = if reborn { crate::ui::REBORN_CRIMSON } else { ORANGE };
    let hi = if reborn { crate::ui::REBORN_CYAN } else { CYAN };
    for (h, over, socket, mut to) in &mut rows {
        let (back, edge) = match (h.1, socket) {
            (Part::Row, _) => if h.0 == menu.selected {
                (if reborn { hi.with_alpha(0.11) } else { GLASS.with_alpha(0.115) }, accent)
            } else {
                (CLEAR, accent.with_alpha(0.0))
            },
            (_, Some(s)) if over.0 && s.0 != ORANGE && s.0 != accent => (HOT, hi.with_alpha(0.55)),
            (_, Some(s)) => (s.0, s.1),
            _ => (if over.0 { HOT } else { CLEAR }, CLEAR),
        };
        to.set_if_neq(Glide { back, edge });
    }
    for (n, mut c) in &mut names {
        c.set_if_neq(TextColor(if n.0 == menu.selected { Color::WHITE } else { DIM }));
    }
    for (n, mut i) in &mut emblems {
        let want = if n.0 == menu.selected { accent } else { FAINT };
        if i.color != want {
            i.color = want;
        }
    }
    for (mut t, mut c) in &mut note {
        let (line, color) = words(&menu, &settings, &session, able.as_ref().is_some_and(|a| a.0), *dlss);
        t.set_if_neq(Text(line));
        c.set_if_neq(TextColor(color));
    }
}

/// What the choice under the cursor means, where a name is not enough.
fn words(menu: &Menu, settings: &Settings, session: &Session, able: bool, dlss: Support) -> (String, Color) {
    let problem = session.problem.clone().filter(|_| menu.page == Page::Main);
    let connecting = session.net.is_some() && menu.page == Page::Main;
    let about = match menu.rows.get(menu.selected).map(|r| r.act) {
        Some(Act::Adjust(Knob::GameMode)) => Some(match settings.gameplay.mode {
            GameMode::Legacy => "Classic 6-district realistic city, OG PARKOUR Legacy pacing, 5-slot gear, 15 trials, 15 missions & 6 races",
            GameMode::Reborn => "Futuristic Mirror's Edge Catalyst-style Glass City, weighty Flow physics, Shift Dash, Swing Bars, Billboards & Mag-Trams",
        }),
        Some(Act::SwitchMode) => Some("Switch immediately between LEGACY (classic city) and REBORN (futuristic Glass City) in solo/host sessions"),
        Some(Act::Adjust(Knob::Downshift)) => Some(match settings.gameplay.downshift_mode {
            DownshiftMode::Legacy => "Straight down, speed untouched. Coil first for a downslam on the spot",
            DownshiftMode::New => "Down with a burst toward your keys or view. Faster still off cables",
        }),
        Some(Act::Adjust(Knob::Boots)) => Some("Off: anyone can downshift. On: only with Impact Boots, like later versions"),
        Some(Act::Adjust(Knob::Vault)) => Some(match settings.gameplay.vault_control {
            VaultControl::Toggle => "A key switches between Monkey (up) and Speed (on). Both take a press of jump",
            VaultControl::Auto => "At an obstacle: hold jump for Monkey, tap it at speed for Speed",
        }),
        Some(Act::Adjust(Knob::HoldWallrun)) => Some(if settings.gameplay.hold_to_wallrun {
            "Hold jump to stay on the wall. Let go to kick off: early on, that is a crisp dash"
        } else {
            "Jump once to run along a wall, and once more to kick off it"
        }),
        Some(Act::Adjust(Knob::Thrusters)) => Some(match settings.gameplay.thrusters_input {
            Thrusters::Original => "Crouch and jump together, in midair",
            Thrusters::Dedicated => "One key, in midair: the right-leg key, or the one under Keybinds",
        }),
        Some(Act::Adjust(Knob::BodyFade | Knob::ArmsFade)) => Some("0% is solid, 100% is gone. Others always see all of you"),
        Some(Act::Adjust(Knob::Lighting)) => Some(match settings.graphics.lighting {
            Lighting::Standard => "Shadow maps, a panorama of the city, and on High and Ultra reflections found on screen",
            _ if !able => "This graphics card cannot trace rays: the standard lighting is used",
            Lighting::Traced => "Hardware rays for sunlight, reflections and one bounce of light, cleaned of noise",
            Lighting::PathTraced => "Light bounces on until it is gone, and street lamps and neon really light the street. The dearest",
        }),
        Some(Act::Adjust(Knob::Upscaling)) => Some(match settings.graphics.upscaling {
            Upscaling::Off if dlss.scaling => "The city is drawn with every pixel the window has",
            Upscaling::Off => dlss.why,
            Upscaling::Dlss if !dlss.scaling => dlss.why,
            Upscaling::Dlss => "A network on the RTX card builds each frame from several smaller ones. Close to native, and faster",
            Upscaling::Fsr => "Drawn smaller, then enlarged along its edges and sharpened. Menus stay native",
        }),
        Some(Act::Adjust(Knob::UpscaleQuality)) if settings.graphics.upscaling == Upscaling::Off => Some("Upscaling is off: every pixel is drawn. Choose an upscaler above first"),
        Some(Act::Adjust(Knob::UpscaleQuality)) => Some("Share of the window's width and height the city is drawn at. Less is faster and softer"),
        Some(Act::Adjust(Knob::RayReconstruction)) => Some(match &settings.graphics {
            _ if !dlss.rays => "Needs NVIDIA DLSS on a GeForce RTX card",
            g if g.upscaling != Upscaling::Dlss => "Works together with DLSS: choose it under Upscaling first",
            g if g.lighting == Lighting::Standard => "Cleans the noise of rays: choose a ray traced lighting mode first",
            g if g.ray_reconstruction => "NVIDIA's network cleans the rays' noise, in place of the game's own filters",
            _ => "The game's own filters clean the rays' noise, and DLSS only enlarges",
        }),
        Some(Act::Adjust(Knob::LowLatency)) => Some(match settings.graphics.low_latency {
            Latency::Off => "The usual queue: frames may wait for the graphics card after reading the mouse",
            Latency::On => "One frame in flight: the mouse is read once the card has only the newest frame left",
            Latency::Pacing => "The mouse is read just in time for the card to come free. The quickest, for a few FPS less",
        }),
        Some(Act::Adjust(Knob::FrameWarp)) => Some(if settings.graphics.frame_warp {
            "The finished picture is turned to where the mouse is by then: looking round lags a millisecond or two, whatever the frame rate"
        } else {
            "Pictures are shown as they were begun. On: the graphics card turns each to the newest mouse position before showing it"
        }),
        Some(Act::Adjust(Knob::Sync)) => Some(match settings.graphics.sync {
            Sync::Immediate => "Shown at once, with tearing. The quickest",
            Sync::Mailbox => "The newest frame at each refresh: no tearing, a little later",
            Sync::Fifo => "Every frame waits its turn: no tearing, the latest",
        }),
        Some(Act::Adjust(Knob::Time)) => Some("Sun and moon move on to it. The time-of-day key does the same while playing"),
        Some(Act::Adjust(Knob::Cycle)) => Some("Sun, moon and stars go round, lamps and windows come on at dusk and go out at dawn"),
        Some(Act::Adjust(Knob::DayLength)) => Some("How long a whole day takes while the cycle is on"),
        Some(Act::Adjust(Knob::Weather)) => Some("Dynamic: fair and foul weather take turns every two minutes. The weather key steps through them all"),
        Some(Act::Adjust(Knob::Timing)) => Some("Milliseconds of climb boosts and landing rolls, briefly under the crosshair"),
        Some(Act::Adjust(Knob::ShowFps)) => Some("Frames a second, and milliseconds from the mouse to the screen, in the top left corner"),
        Some(Act::Adjust(Knob::ThirdPerson)) => Some("The camera key switches this at any time"),
        Some(Act::Adjust(Knob::OwnBody)) => Some("Your own chest and legs when you look down"),
        Some(Act::Adjust(Knob::Telemetry)) => Some("Speed, arms, climb boosts and fall risk in the corner"),
        Some(Act::SaveSlot(_)) => Some("Save your current position into the active slot (requires 0.5 s continuous grounded time)"),
        Some(Act::LoadSlot(_)) => Some("Enter/Click loads (cancels active runs), Left saves here, Right clears slot"),
        Some(Act::ClearSlot(_)) => Some("Clear this saved position slot"),
        Some(Act::Adjust(Knob::LiveSync)) => Some("Sync sun angle & sky to your real-world local clock and optional live HTTPS weather (default Off)"),
        Some(Act::Adjust(Knob::LiveIpGeo)) => Some("Explicit opt-in: allow approximate city lookup from IP address when no City/ZIP is entered"),
        Some(Act::LiveCity) => Some("Click/Enter and type a City or ZIP code for keyless Open-Meteo weather (no IP lookup needed)"),
        Some(Act::LiveApproveCity) => Some("Grant permission for HTTPS weather fetches using your entered City / ZIP (15 min cache)"),
        Some(Act::LiveApproveIp) => Some("Grant permission for coarse IP city lookup + Open-Meteo HTTPS weather (15 min cache)"),
        Some(Act::LiveClockOnly) => Some("Sync real-world local time of day strictly offline — zero network requests"),
        Some(Act::LiveDecline) => Some("Keep real-world sync disabled — zero network requests"),
        Some(Act::LiveRefresh) => Some("Fetch updated live weather now in the background without hitching frames"),
        _ => None,
    };
    match (problem, connecting, &menu.note) {
        (Some(e), ..) => (e, Color::srgb(1.0, 0.5, 0.4)),
        (None, true, _) => (format!("Connecting to {}...", session.label), CYAN),
        (_, _, Some(n)) => (n.clone(), ORANGE),
        _ => (about.unwrap_or_default().into(), DIM),
    }
}

pub fn input(
    mut commands: Commands,
    mut menu: ResMut<Menu>,
    (mut keys, mut clicks): (MessageReader<KeyboardInput>, MessageReader<MouseButtonInput>),
    mouse: Res<ButtonInput<MouseButton>>,
    hovered: Query<(&Hit, &Hovered)>,
    mut settings: ResMut<Settings>,
    mut session: ResMut<Session>,
    mut trials: ResMut<Trials>,
    mut room: ResMut<Room>,
    (args, sounds, mut board): (Res<Args>, Res<Sounds>, ResMut<Board>),
    (screen, mut next, mut exit): (Res<State<Screen>>, ResMut<NextState<Screen>>, MessageWriter<AppExit>),
    mut chat: ResMut<ChatBox>,
    (mut was_open, mut pointer): (Local<bool>, Local<(Option<Vec2>, u8)>),
    (windows, dlss): (Query<&Window, With<PrimaryWindow>>, Res<Support>),
    (mut profile, city, mut player, mut feed, mut contest, mut jobs, mut racing, mut school, mut live, mut active_mode): (
        ResMut<crate::profile::Profile>,
        Res<crate::city_view::CityRes>,
        ResMut<crate::player::Player>,
        ResMut<crate::hud::Feed>,
        ResMut<crate::contest::Contest>,
        ResMut<crate::missions::Jobs>,
        ResMut<crate::races::Racing>,
        ResMut<crate::school::School>,
        ResMut<crate::live_weather::LiveWeather>,
        Option<ResMut<crate::modes_client::ActiveMode>>,
    ),
) {
    // A pointer at rest leaves the choice to the arrow keys. What it is over is known a
    // frame or two after it moves.
    let at = windows.single().ok().and_then(|w| w.cursor_position());
    *pointer = if at != pointer.0 { (at, 3) } else { (at, pointer.1.saturating_sub(1)) };
    let moving = pointer.1 > 0;
    let playing = *screen.get() == Screen::Playing;
    if menu.page == Page::Board {
        // It listens for itself.
        clicks.clear();
        keys.clear();
        *was_open = true;
        return;
    }
    if menu.page == Page::Closed {
        clicks.clear();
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

    // Rebinding swallows everything until a key arrives.
    if let Some((action, slot)) = menu.capture {
        let mut got = None;
        for k in keys.read().filter(|k| k.state == ButtonState::Pressed && !k.repeat) {
            got = got.or(Some(if k.key_code == KeyCode::Escape { None } else { Some(Bind::Key(k.key_code)) }));
        }
        for c in clicks.read().filter(|c| c.state == ButtonState::Pressed) {
            got = got.or(Some(Some(Bind::Mouse(c.button))));
        }
        if let Some(bind) = got {
            menu.capture = None;
            menu.dirty = true;
            menu.note = None;
            if let Some(b) = bind {
                let name = b.name();
                menu.note = match settings.binds.set(action, slot, b) {
                    Rebind::Done => Some(format!("{} is now {name}", action.label())),
                    Rebind::Swapped(o) => Some(format!("{name} was {}: now {}", o.label(), settings.binds.text(o))),
                    Rebind::Taken(o) => Some(format!("{name} was {}, which now has no key", o.label())),
                    Rebind::Refused => Some("That key cannot be used".into()),
                };
                save(&settings, &args);
                play(&mut commands, &sounds, Sfx::Click, settings.audio.master, 1.2);
            }
        }
        return;
    }
    clicks.clear();

    let mut act = None;
    let mut nudge = None;
    let mut slot = None;
    for (h, over) in &hovered {
        if !over.0 {
            continue;
        }
        let (left, right) = (mouse.just_pressed(MouseButton::Left), mouse.just_pressed(MouseButton::Right));
        if (moving || left || right) && !menu.editing {
            menu.selected = h.0;
        }
        match h.1 {
            Part::Row if left => {
                menu.editing = false;
                act = menu.rows.get(h.0).map(|r| r.act);
            }
            Part::Nudge(d) if left => nudge = Some((h.0, d)),
            Part::Slot(s) if left || right => slot = Some((h.0, s, right)),
            _ => {}
        }
    }
    if nudge.is_some() || slot.is_some() {
        act = None;
    }
    let count = menu.rows.len().max(1);
    for k in keys.read() {
        if k.state != ButtonState::Pressed {
            continue;
        }
        let current = menu.rows.get(menu.selected).map(|r| r.act);
        if menu.editing {
            let field = match current {
                Some(Act::Name) => Some((&mut settings.player.name, MAX_NAME)),
                Some(Act::Address) => Some((&mut settings.player.server, 64)),
                Some(Act::LiveCity) => Some((&mut settings.environment.live_city_query, 64)),
                _ => None,
            };
            if let Some((field, max)) = field {
                match &k.logical_key {
                    Key::Enter | Key::Escape | Key::Tab => {
                        menu.editing = false;
                        settings.repair();
                        save(&settings, &args);
                    }
                    Key::Backspace => {
                        field.pop();
                    }
                    _ => {
                        for c in k.text.iter().flat_map(|t| t.chars()).filter(|c| !c.is_control()) {
                            if field.chars().count() < max {
                                field.push(c);
                            }
                        }
                    }
                }
                menu.dirty = true;
            }
            continue;
        }
        match k.key_code {
            KeyCode::ArrowDown => {
                menu.selected = (menu.selected + 1) % count;
                continue;
            }
            KeyCode::ArrowUp => {
                menu.selected = (menu.selected + count - 1) % count;
                continue;
            }
            KeyCode::ArrowLeft => nudge = Some((menu.selected, -1.0)),
            KeyCode::ArrowRight => nudge = Some((menu.selected, 1.0)),
            KeyCode::Enter | KeyCode::NumpadEnter if !k.repeat => act = current,
            KeyCode::Escape if !k.repeat => act = Some(Act::Back),
            _ => continue,
        }
        menu.dirty = true;
    }
    if let Some((i, d)) = nudge {
        match menu.rows.get(i).map(|r| r.act) {
            Some(Act::Adjust(knob)) => {
                let was_live = settings.environment.live_sync;
                turn(knob, &mut settings, &room, d);
                if knob == Knob::LiveSync && !was_live && settings.environment.live_sync && !settings.environment.live_weather_consent {
                    // Explicit permission dialog on first enable!
                    settings.environment.live_sync = false;
                    menu.open(Page::LiveWeatherConsent);
                    play(&mut commands, &sounds, Sfx::Click, settings.audio.master, 1.0);
                    return;
                }
                if knob == Knob::LiveIpGeo && settings.environment.live_ip_geo {
                    live.request_refresh();
                }
                if of_the_sky(knob) {
                    let e = &mut settings.environment;
                    // From the hour it is, unless that is what was turned.
                    if knob == Knob::Cycle {
                        e.cycle = room.climate.now.cycle.is_none();
                    }
                    let from = if knob == Knob::Time { e.hour } else { room.hour };
                    e.hour = from;
                    let choice = e.choice(from);
                    room::choose(&mut room, &mut session, choice);
                }
                if knob == Knob::Upscaling && settings.graphics.upscaling == Upscaling::Dlss && !dlss.scaling {
                    // Not on this card: on to the next.
                    turn(knob, &mut settings, &room, d);
                }
                menu.dirty = true;
                save(&settings, &args);
                play(&mut commands, &sounds, Sfx::Click, settings.audio.master, 1.2);
            }
            Some(Act::LoadSlot(idx)) if menu.page == Page::SavedPositions => {
                act = Some(if d < 0.0 { Act::SaveSlot(idx) } else { Act::ClearSlot(idx) });
            }
            _ => {}
        }
    }
    if let Some((i, s, clear)) = slot
        && let Some(Act::Bind(a)) = menu.rows.get(i).map(|r| r.act)
    {
        if clear {
            settings.binds.clear(a, s);
            save(&settings, &args);
        } else {
            // An empty first slot fills before the second.
            menu.capture = Some((a, s.min(settings.binds.get(a).len())));
            menu.note = Some(format!("{}: press a key or mouse button, Escape cancels", a.label()));
        }
        menu.dirty = true;
    }
    let Some(act) = act else { return };
    play(&mut commands, &sounds, Sfx::Click, settings.audio.master, 1.0);
    let home = if playing { Page::Pause } else { Page::Main };
    match act {
        Act::Solo => session.open(Launch::Solo, &args, &settings),
        Act::Host => session.open(Launch::Host, &args, &settings),
        Act::Join => session.open(Launch::Join, &Args { connect: String::new(), ..args.clone() }, &settings),
        Act::Name | Act::Address | Act::LiveCity => menu.editing = true,
        Act::Open(p) => menu.open(p),
        Act::Back => match menu.page {
            Page::Pause | Page::Loadout => menu.open(Page::Closed),
            Page::Main => {}
            Page::Keybinds if menu.from == Page::Pause => menu.open(home),
            Page::LiveWeatherConsent => menu.open(Page::Environment),
            Page::Gameplay | Page::Visuals | Page::Camera | Page::Keybinds | Page::Graphics | Page::Sound | Page::Environment => menu.open(Page::Settings),
            _ => menu.open(home),
        },
        Act::Resume => menu.open(Page::Closed),
        Act::SwitchMode => {
            if let Some(a) = active_mode.as_deref_mut() {
                a.leave(&mut commands, &mut session);
            }
            trials.cancel();
            contest.now = crate::contest::Now::Free;
            *jobs = default();
            racing.mine = None;
            *school = default();
            settings.gameplay.mode = settings.gameplay.mode.toggle();
            save(&settings, &args);
            let launch = if session.label.starts_with("Hosting") { Launch::Host } else { Launch::Solo };
            let mut next_args = args.clone();
            next_args.mode = Some(settings.gameplay.mode);
            session.open(launch, &next_args, &settings);
            menu.open(Page::Closed);
        }
        Act::Leave => {
            trials.cancel();
            next.set(Screen::Menu);
        }
        Act::Tab(t) if playing => {
            board.turn_to(t);
            menu.open(Page::Board);
        }
        Act::Tab(t) => {
            board.wanted = Some(t);
            session.open(Launch::Solo, &args, &settings);
        }
        Act::Quit => {
            session.close();
            exit.write(AppExit::Success);
        }
        Act::Bind(a) => {
            menu.capture = Some((a, 0));
            menu.note = Some(format!("{}: press a key or mouse button, Escape cancels", a.label()));
        }
        Act::ResetBinds => {
            settings.binds = default();
            menu.note = Some("Every key is back to its default".into());
            save(&settings, &args);
        }
        Act::Adjust(Knob::GameMode) => {
            turn(Knob::GameMode, &mut settings, &room, 1.0);
            save(&settings, &args);
        }
        Act::SaveSlot(idx) => {
            if active_mode.as_ref().is_some_and(|a| a.is_ranked()) {
                let msg = "Saved Positions locked in Ranked";
                menu.note = Some(msg.into());
                feed.ping_save(msg, crate::ui::RED);
                play(&mut commands, &sounds, Sfx::Miss, settings.audio.master, 1.0);
                return;
            }
            let key = shared::progress::saved_key(city.city.mode, city.city.seed);
            let snap = player.sim.clone();
            let slots = profile.data.saved_positions.entry(key).or_default();
            match slots.save(idx, &snap) {
                Ok(_) => {
                    profile.touch();
                    let msg = format!("SAVED SLOT {}", idx + 1);
                    menu.note = Some(msg.clone());
                    feed.ping_save(msg, crate::ui::GREEN);
                    play(&mut commands, &sounds, Sfx::Ring, settings.audio.master, 1.15);
                }
                Err(reason) => {
                    let msg = reason.message();
                    menu.note = Some(msg.into());
                    feed.ping_save(msg, crate::ui::AMBER);
                    play(&mut commands, &sounds, Sfx::Miss, settings.audio.master, 1.0);
                }
            }
        }
        Act::LoadSlot(idx) => {
            if active_mode.as_ref().is_some_and(|a| a.is_ranked()) {
                let msg = "Saved Positions locked in Ranked";
                menu.note = Some(msg.into());
                feed.ping_save(msg, crate::ui::RED);
                play(&mut commands, &sounds, Sfx::Miss, settings.audio.master, 1.0);
                return;
            }
            let key = shared::progress::saved_key(city.city.mode, city.city.seed);
            let saved = profile.data.saved_positions.get_mut(&key).and_then(|st| {
                st.active = idx % shared::saved_pos::SAVE_SLOTS;
                st.get(idx)
            });
            if let Some(sp) = saved {
                let was_active = contest.now != crate::contest::Now::Free || trials.active.is_some();
                let mut table = crate::contest::Table {
                    contest: &mut contest,
                    trials: &mut trials,
                    jobs: &mut jobs,
                    racing: &mut racing,
                    school: &mut school,
                    player: &mut player,
                    session: &mut session,
                    profile: &profile,
                    city: &city.city,
                    opened: None,
                };
                table.clear();
                player.teleport(sp.pos, sp.yaw);
                player.pitch = sp.pitch;
                player.sim.pitch = sp.pitch;
                player.sim.grounded_time = 0.0;
                let msg = if was_active {
                    format!("LOADED SLOT {} (run cancelled)", idx + 1)
                } else {
                    format!("LOADED SLOT {}", idx + 1)
                };
                feed.ping_save(msg, crate::ui::CYAN);
                play(&mut commands, &sounds, Sfx::Respawn, settings.audio.master, 1.0);
                menu.open(Page::Closed);
            } else {
                menu.note = Some(format!("Slot {} is empty", idx + 1));
                play(&mut commands, &sounds, Sfx::Miss, settings.audio.master, 1.0);
            }
        }
        Act::ClearSlot(idx) => {
            let key = shared::progress::saved_key(city.city.mode, city.city.seed);
            if let Some(st) = profile.data.saved_positions.get_mut(&key) {
                st.clear(idx);
                profile.touch();
            }
            let msg = format!("Cleared Slot {}", idx + 1);
            feed.ping_save(msg.clone(), crate::ui::DIM);
            menu.note = Some(msg);
        }
        Act::StartTagClassic => {
            if let Some(a) = active_mode.as_deref_mut() {
                a.pending = Some(crate::modes_client::PendingMode::Tag(shared::modes::TagVariant::Classic));
            }
            menu.open(Page::Closed);
        }
        Act::StartTagInfection => {
            if let Some(a) = active_mode.as_deref_mut() {
                a.pending = Some(crate::modes_client::PendingMode::Tag(shared::modes::TagVariant::Infection));
            }
            menu.open(Page::Closed);
        }
        Act::StartHideSeekHider => {
            if let Some(a) = active_mode.as_deref_mut() {
                a.pending = Some(crate::modes_client::PendingMode::HideSeek { player_seeker: false });
            }
            menu.open(Page::Closed);
        }
        Act::StartHideSeekSeeker => {
            if let Some(a) = active_mode.as_deref_mut() {
                a.pending = Some(crate::modes_client::PendingMode::HideSeek { player_seeker: true });
            }
            menu.open(Page::Closed);
        }
        Act::StartRankedTrial => {
            if let Some(a) = active_mode.as_deref_mut() {
                a.pending = Some(crate::modes_client::PendingMode::RankedTrial(0));
            }
            profile.data.sandbox = false;
            player.tune = shared::movement::Tuning::default();
            let mut table = crate::contest::Table {
                contest: &mut contest,
                trials: &mut trials,
                jobs: &mut jobs,
                racing: &mut racing,
                school: &mut school,
                player: &mut player,
                session: &mut session,
                profile: &profile,
                city: &city.city,
                opened: None,
            };
            table.start(crate::contest::Now::Trial(0, false));
            menu.open(Page::Closed);
        }
        Act::StartRankedTag => {
            if let Some(a) = active_mode.as_deref_mut() {
                a.pending = Some(crate::modes_client::PendingMode::RankedTag);
            }
            profile.data.sandbox = false;
            player.tune = shared::movement::Tuning::default();
            menu.open(Page::Closed);
        }
        Act::StartFloorIsLava => {
            if let Some(a) = active_mode.as_deref_mut() {
                a.pending = Some(crate::modes_client::PendingMode::FloorIsLava);
            }
            menu.open(Page::Closed);
        }
        Act::LeaveActivityMode => {
            if let Some(a) = active_mode.as_deref_mut() {
                a.pending = Some(crate::modes_client::PendingMode::Leave);
            }
            menu.open(Page::Closed);
        }
        Act::LiveApproveCity => {
            settings.environment.live_sync = true;
            settings.environment.live_weather_consent = true;
            settings.environment.live_ip_geo = false;
            live.request_refresh();
            save(&settings, &args);
            menu.open(Page::Environment);
            menu.note = Some("Live Weather enabled for entered City / ZIP".into());
        }
        Act::LiveApproveIp => {
            settings.environment.live_sync = true;
            settings.environment.live_weather_consent = true;
            settings.environment.live_ip_geo = true;
            settings.environment.live_lat = None;
            settings.environment.live_lon = None;
            live.request_refresh();
            save(&settings, &args);
            menu.open(Page::Environment);
            menu.note = Some("Live Weather enabled with approximate IP city lookup".into());
        }
        Act::LiveClockOnly => {
            settings.environment.live_sync = true;
            settings.environment.live_weather_consent = false;
            settings.environment.live_ip_geo = false;
            save(&settings, &args);
            menu.open(Page::Environment);
            menu.note = Some("Using offline local system clock only (zero network calls)".into());
        }
        Act::LiveDecline => {
            settings.environment.live_sync = false;
            settings.environment.live_weather_consent = false;
            settings.environment.live_ip_geo = false;
            save(&settings, &args);
            menu.open(Page::Environment);
            menu.note = Some("Live Time & Weather kept Off".into());
        }
        Act::LiveRefresh => {
            live.request_refresh();
            menu.note = Some(live.readout());
        }
        Act::Adjust(_) => {}
    }
    menu.dirty = true;
}

/// Automated runs and tests must never change a person's settings.
pub fn save(settings: &Settings, args: &Args) {
    if !args.automated() && !cfg!(test) {
        settings.save();
    }
}

pub fn enter_menu(mut menu: ResMut<Menu>) {
    menu.open(Page::Main);
}

pub fn enter_game(mut menu: ResMut<Menu>) {
    menu.open(Page::Closed);
}

/// A menu is up during a session.
fn menu_in_game(screen: Screen, page: Page) -> bool {
    screen == Screen::Playing && page != Page::Closed
}

/// Decide who owns the mouse and keyboard.
pub fn focus(
    menu: Res<Menu>,
    chat: Res<ChatBox>,
    screen: Res<State<Screen>>,
    mut focus: ResMut<Focus>,
    mut cursor: Query<(&mut CursorOptions, &mut Window), With<PrimaryWindow>>,
    args: Res<Args>,
) {
    let playing = *screen.get() == Screen::Playing && menu.page == Page::Closed;
    let Ok((mut c, mut w)) = cursor.single_mut() else { return };
    // A pretended hand works in the background, too.
    focus.game = playing && !chat.open && (w.focused || args.flick.is_some());
    // Automated runs must not steal the mouse from whoever is at the desk.
    let grab = playing && w.focused && !args.automated();
    if c.visible == grab {
        c.visible = !grab;
        c.grab_mode = if grab { CursorGrabMode::Locked } else { CursorGrabMode::None };
        // Put a freed pointer where it will be seen, not wherever it was locked.
        if !grab && menu_in_game(*screen.get(), menu.page) && w.focused {
            let middle = w.size() * 0.5;
            w.set_cursor_position(Some(middle));
        }
    }
}

/// Window mode, size and sync follow the settings live.
pub fn window(settings: Res<Settings>, args: Res<Args>, mut w: Query<&mut Window, With<PrimaryWindow>>, mut last: Local<Option<(WindowKind, [u32; 2])>>) {
    if !settings.is_changed() {
        return;
    }
    let Ok(mut w) = w.single_mut() else { return };
    let g = &settings.graphics;
    let want = (g.window, g.resolution);
    // A size given on the command line wins; the first pass only takes note.
    if args.windowed.is_some() || last.replace(want).is_none_or(|l| l == want) {
        return;
    }
    match g.window {
        WindowKind::Borderless => w.mode = WindowMode::BorderlessFullscreen(MonitorSelection::Current),
        WindowKind::Windowed => {
            w.mode = WindowMode::Windowed;
            w.resolution.set(g.resolution[0] as f32, g.resolution[1] as f32);
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::binds::Binds;
    use crate::city_view::CityRes;
    use crate::harness::Game;
    use crate::player::Player;
    use crate::profile::Profile;
    use shared::movement::MoveState;

    fn keybinds() -> Game {
        let mut g = Game::playing();
        assert!(!g.pointer_free());
        g.tap(KeyCode::Escape);
        assert!(g.page() == Page::Pause && g.pointer_free());
        g.click("Settings");
        g.click("Keybinds");
        assert_eq!(g.page(), Page::Keybinds);
        g
    }

    /// Where slot `n` of an action is on screen.
    fn slot(g: &mut Game, a: Action, n: usize) -> Vec2 {
        let i = Action::ALL.iter().position(|x| *x == a).unwrap();
        let mut q = g.app.world_mut().query::<(Entity, &Hit)>();
        let (e, _) = q.iter(g.app.world()).find(|(_, h)| **h == Hit(i, Part::Slot(n))).expect("no such slot");
        g.place(e).expect("slot is not on screen").center()
    }

    #[test]
    fn every_slot_takes_a_key_or_a_mouse_button() {
        let mut g = keybinds();
        g.click("Reset to Legacy Defaults");
        // Two spare inputs, so nothing here depends on trading keys around.
        let (key, button) = (KeyCode::F11, MouseButton::Forward);
        for a in Action::ALL {
            for n in 0..SLOTS {
                for mouse in [false, true] {
                    let before = g.settings().binds.get(*a).len();
                    let at = slot(&mut g, *a, n);
                    g.click_at(at, MouseButton::Left);
                    assert!(g.sees("press..."), "{a:?} slot {n} did not start listening");
                    if mouse { g.tap_mouse(button) } else { g.tap(key) }
                    let want = if mouse { Bind::Mouse(button) } else { Bind::Key(key) };
                    let got = g.settings().binds.get(*a).to_vec();
                    assert_eq!(got.get(n.min(before)), Some(&want), "{a:?} slot {n}: {got:?}");
                    assert!(!g.sees("press..."), "still listening after {want:?}");
                    // Everything else kept its keys.
                    for o in Action::ALL.iter().filter(|o| *o != a) {
                        assert_eq!(g.settings().binds.get(*o), Binds::default().get(*o), "{a:?} disturbed {o:?}");
                    }
                    g.frames(2);
                    assert!(g.sees(want.name()), "the menu does not show {}", want.name());
                    g.app.world_mut().resource_mut::<Settings>().binds = default();
                    g.frames(3);
                }
            }
        }
    }

    #[test]
    fn rebinding_works_in_game_and_reset_brings_everything_back() {
        let mut g = keybinds();
        assert!(["Jump / Wallclimb / Wallrun / Vault", "Roll / Coil / Slide / Dropdown", "Crouch / Crawl / Downshift", "Charge", "Switch Vault Mode"].iter().all(|t| g.sees(t)));
        assert!(!g.sees("Sprint") && !g.sees("sprint"));
        // Roll onto a mouse button, jump onto F; a taken key trades places.
        let at = slot(&mut g, Action::DownMovement, 0);
        g.click_at(at, MouseButton::Left);
        g.tap_mouse(MouseButton::Right);
        let at = slot(&mut g, Action::UpMovement, 0);
        g.click_at(at, MouseButton::Left);
        g.tap(KeyCode::KeyF);
        let at = slot(&mut g, Action::Charge, 0);
        g.click_at(at, MouseButton::Left);
        g.tap(KeyCode::KeyE);
        let b = &g.settings().binds;
        assert_eq!((b.text(Action::DownMovement), b.text(Action::UpMovement)), ("MouseRight".into(), "F".into()));
        assert_eq!((b.text(Action::Charge), b.text(Action::UseLeftArmGear)), ("E".into(), "MouseMiddle".into()));
        // Escape while listening changes nothing and stays on the page.
        let at = slot(&mut g, Action::Walk, 0);
        g.click_at(at, MouseButton::Left);
        g.tap(KeyCode::Escape);
        assert_eq!((g.page(), g.settings().binds.text(Action::Walk)), (Page::Keybinds, "LeftAlt".into()));
        // Right click clears a slot.
        let at = slot(&mut g, Action::Crouch, 1);
        g.click_at(at, MouseButton::Right);
        assert_eq!(g.settings().binds.text(Action::Crouch), "LeftControl");

        // Out to the game, where the new inputs do the job and the old ones nothing.
        for _ in 0..3 {
            g.tap(KeyCode::Escape);
        }
        assert!(g.page() == Page::Closed && !g.pointer_free());
        g.press(KeyCode::KeyW);
        g.frames(60);
        g.press(KeyCode::ShiftLeft);
        g.frames(6);
        assert_eq!(g.player().sim.state, MoveState::Run);
        g.press_mouse(MouseButton::Right);
        g.frames(6);
        assert_eq!(g.player().sim.state, MoveState::Slide);

        g.tap(KeyCode::Escape);
        g.click("Settings");
        g.click("Keybinds");
        g.click("Reset to Legacy Defaults");
        assert_eq!(g.settings().binds, Binds::default());
        g.frames(2);
        for a in Action::ALL {
            for b in Binds::default().get(*a) {
                assert!(g.sees(b.name()), "{} is not shown for {a:?}", b.name());
            }
        }
    }

    #[test]
    fn the_gameplay_page_changes_the_rules_live() {
        let mut g = Game::playing();
        g.tap(KeyCode::Escape);
        g.click("Settings");
        g.click("Gameplay");
        assert!(["Vault control", "G Toggle", "Downshift mode", "Legacy (Straight Down)", "Downshift needs boots"].iter().all(|t| g.sees(t)));
        // The plus beside a row, by its place on screen.
        let turn = |g: &mut Game, label: &str| {
            let y = g.find(label).center().y;
            let plus = g.texts().into_iter().find(|t| t.1 == "\u{203A}" && (t.2.center().y - y).abs() < 12.0).expect("nothing to press on that row");
            g.click_at(plus.2.center(), MouseButton::Left);
        };
        turn(&mut g, "Downshift mode");
        turn(&mut g, "Vault control");
        turn(&mut g, "Downshift needs boots");
        assert!(g.sees("New (Forward Boost)") && g.sees("Auto"));
        let s = &g.settings().gameplay;
        assert_eq!((s.downshift_mode, s.vault_control, s.downshift_requires_boots), (DownshiftMode::New, VaultControl::Auto, true));
        let p = &g.player().sim;
        assert_eq!((p.downshift_mode, p.vault_control, p.downshift_boots), (DownshiftMode::New, VaultControl::Auto, true));
        turn(&mut g, "Downshift mode");
        assert!(g.sees("Legacy (Straight Down)"));
    }

    #[test]
    fn every_keybind_row_fits_on_small_and_large_screens() {
        for size in [UVec2::new(1280, 720), UVec2::new(1600, 900), UVec2::new(3440, 1440)] {
            let mut g = Game::sized(size);
            g.tap(KeyCode::Escape);
            g.click("Settings");
            g.click("Keybinds");
            let screen = Rect::from_corners(Vec2::ZERO, size.as_vec2());
            let mut lines: Vec<(String, Rect)> = g.texts().into_iter().map(|t| (t.1, t.2)).collect();
            assert!(lines.len() > 45, "{}", lines.len());
            for (t, r) in &lines {
                assert!(screen.contains(r.min) && screen.contains(r.max), "\"{t}\" is off a {size} screen: {r:?}");
                let title = t == "KEYBINDS";
                assert!(title || r.height() < 32.0 * size.y as f32 / 1080.0, "\"{t}\" wraps at {size}: {r:?}");
            }
            // No line runs into the next one.
            lines.sort_by(|a, b| a.1.min.y.total_cmp(&b.1.min.y));
            for (i, a) in lines.iter().enumerate() {
                for b in &lines[i + 1..] {
                    let o = a.1.intersect(b.1).size();
                    assert!(o.x <= 1.0 || o.y <= 3.0, "\"{}\" covers \"{}\" at {size}", a.0, b.0);
                }
            }
        }
    }

    /// Down over a page one pixel at a time, resting on each: whatever the pointer does,
    /// the choice moves at most once from one row to the next and never back.
    fn sweep(page: Page, size: UVec2) {
        let mut g = Game::sized(size);
        g.tap(KeyCode::Escape);
        g.app.world_mut().resource_mut::<Menu>().open(page);
        g.frames(4);
        let mut q = g.app.world_mut().query::<(Entity, &Hit)>();
        let rows: Vec<Entity> = q.iter(g.app.world()).filter(|(_, h)| h.1 == Part::Row).map(|r| r.0).collect();
        let places: Vec<Rect> = rows.iter().filter_map(|e| g.place(*e)).collect();
        assert_eq!(places.len(), g.app.world().resource::<Menu>().rows.len());
        let (top, bottom) = (places.iter().map(|r| r.min.y).fold(f32::MAX, f32::min), places.iter().map(|r| r.max.y).fold(0.0, f32::max));
        let x = places[0].min.x + 60.0;
        let mut seen: Vec<usize> = vec![];
        for y in top as i32 + 2..bottom as i32 - 2 {
            g.point_at(Vec2::new(x, y as f32));
            for _ in 0..4 {
                let now = g.app.world().resource::<Menu>().at();
                if seen.last() != Some(&now) {
                    seen.push(now);
                }
                g.frames(1);
            }
        }
        assert_eq!(seen, (0..places.len()).collect::<Vec<_>>(), "{page:?} at {size}: the choice jumps about");
    }

    #[test]
    fn hovering_never_flickers_between_graphics_rows() {
        sweep(Page::Graphics, UVec2::new(1600, 900));
    }

    #[test]
    fn hovering_never_flickers_on_other_pages() {
        sweep(Page::Gameplay, UVec2::new(1280, 720));
        sweep(Page::Settings, UVec2::new(2560, 1440));
    }

    /// Bevy forgets a system font that no text has used for two frames, and gives it a new
    /// identity when it comes back. Every size of text then got a new atlas of a megabyte
    /// and the old ones stayed for good, until the card was full.
    #[test]
    fn hours_of_menus_and_talk_need_no_more_memory() {
        let mut g = Game::playing();
        let count = |g: &Game| (g.app.world().resource::<Assets<Image>>().len(), g.app.world().resource::<Assets<Mesh>>().len(), g.app.world().resource::<Assets<StandardMaterial>>().len());
        let mut after = vec![];
        for round in 0..36 {
            g.tap(KeyCode::Escape);
            for page in [Page::Settings, Page::Graphics, Page::Gameplay, Page::Visuals, Page::Loadout, Page::Keybinds, Page::Board] {
                g.app.world_mut().resource_mut::<Menu>().open(page);
                // Long enough without new text for a font to be forgotten.
                g.frames(9);
            }
            g.app.world_mut().resource_mut::<Menu>().open(Page::Closed);
            g.press(KeyCode::KeyW);
            g.frames(12);
            g.release(KeyCode::KeyW);
            g.frames(12);
            if round >= 3 {
                after.push(count(&g));
            }
        }
        assert!(after.iter().all(|a| a.0 <= after[0].0 + 2 && a.1 <= after[0].1 && a.2 <= after[0].2), "images, meshes and materials after each round: {after:?}");
    }

    /// Somewhere near one of the city's anchor spots, looking at it, in midair.
    fn by_a_spot(g: &mut Game) {
        let spot = {
            let city = &g.app.world().resource::<CityRes>().city;
            let near = city.spawn(shared::city::District::Starter).pos;
            *city.features.anchors.iter().min_by(|a, b| a.distance(near).total_cmp(&b.distance(near))).unwrap()
        };
        let mut p = g.app.world_mut().resource_mut::<Player>();
        p.teleport(spot + Vec3::new(0.0, -6.0, 9.0), 0.0);
        p.pitch = 0.4;
        p.sim.vel = Vec3::new(0.0, 4.0, -6.0);
    }

    #[test]
    fn the_left_mouse_button_swings_and_a_click_on_a_menu_never_does() {
        use shared::loadout::{Glove, LeftGear, Loadout};
        let mut g = Game::playing();
        g.app.world_mut().resource_mut::<Profile>().data.sandbox = true;
        g.app.world_mut().resource_mut::<Profile>().data.loadout = Loadout { glove: Glove::AnchorHook, left: LeftGear::Pulse, ..Default::default() };
        g.frames(2);
        by_a_spot(&mut g);
        g.frames(2);
        assert!(g.sees("[ATTACH] [LMB]"), "{:?}", g.texts().iter().map(|t| &t.1).collect::<Vec<_>>());
        g.press_mouse(MouseButton::Left);
        g.frames(2);
        assert_eq!(g.player().sim.state, MoveState::Tether);
        g.tap_mouse(MouseButton::Left);
        // E is the left arm's, spot or no spot.
        by_a_spot(&mut g);
        g.frames(2);
        g.tap(KeyCode::KeyE);
        g.frames(2);
        assert!(g.player().sim.rope.is_none() && g.player().sim.pulse_charges(&g.player().tune).0 < 2, "{:?}", g.player().sim.state);
        // Resume, clicked right beside a spot and with the button held for a while: the
        // click was for the menu.
        g.tap(KeyCode::Escape);
        assert_eq!(g.page(), Page::Pause);
        by_a_spot(&mut g);
        let at = g.find("Resume").center();
        g.point_at(at);
        g.press_mouse(MouseButton::Left);
        assert_eq!(g.page(), Page::Closed);
        g.frames(12);
        assert!(g.player().sim.rope.is_none(), "the click that closed the menu fired the hook");
        // Let go and pressed again it works.
        g.tap_mouse(MouseButton::Left);
        by_a_spot(&mut g);
        g.frames(2);
        g.press_mouse(MouseButton::Left);
        g.frames(2);
        assert_eq!(g.player().sim.state, MoveState::Tether);
    }

    /// Up the lava tower in Reborn the grappler is stowed, and the screen says so: no lock
    /// on a wall, no prompt to attach, no grappler on the gear bar.
    #[test]
    fn the_reborn_gear_bar_says_stowed_up_the_lava_tower() {
        let city = shared::city::City::generate_lava(shared::DEFAULT_SEED, shared::GameMode::Reborn);
        let mut g = Game::playing();
        g.app.world_mut().resource_mut::<Settings>().gameplay.mode = shared::GameMode::Reborn;
        g.app.insert_resource(CityRes::new(city));
        g.frames(2);
        // In the air beside the first tier's wall, looking up it, where a swing would lock.
        {
            let mut p = g.app.world_mut().resource_mut::<Player>();
            p.teleport(Vec3::new(0.0, 12.0, 76.0), 0.0);
            p.pitch = 0.5;
            p.sim.vel = Vec3::new(0.0, 3.0, -4.0);
        }
        g.frames(3);
        let texts: Vec<String> = g.texts().iter().map(|t| t.1.clone()).collect();
        assert!(g.player().sim.is_reborn(), "the runner is in Reborn");
        assert_eq!(texts.iter().filter(|t| *t == "Stowed").count(), 3, "{texts:?}");
        assert!(!texts.iter().any(|t| t.contains("Grappler") || t.contains("[ATTACH]")), "{texts:?}");
        assert!(g.app.world().resource::<crate::hud::Sensed>().0.lock_point.is_none());
    }

    #[test]
    fn thrusters_and_wallruns_follow_the_gameplay_page() {
        use shared::loadout::{LegGear, Loadout};
        let mut g = Game::playing();
        g.app.world_mut().resource_mut::<Profile>().data.sandbox = true;
        g.app.world_mut().resource_mut::<Profile>().data.loadout = Loadout { leg: LegGear::Thrusters, ..Default::default() };
        let fly = |g: &mut Game| {
            let mut p = g.app.world_mut().resource_mut::<Player>();
            let at = p.sim.pos + Vec3::Y * 60.0;
            p.teleport(at, 0.0);
            p.sim.vel = Vec3::new(0.0, -2.0, -8.0);
            g.frames(8);
        };
        let jets = |g: &Game| !g.player().sim.jet_ready();
        fly(&mut g);
        g.tap(KeyCode::KeyC);
        g.tap(KeyCode::KeyV);
        assert!(!jets(&g), "neither key means anything yet");
        g.press(KeyCode::ControlLeft);
        g.tap(KeyCode::Space);
        g.release(KeyCode::ControlLeft);
        assert!(jets(&g), "crouch and jump");
        // Switched over in the menu.
        g.tap(KeyCode::Escape);
        g.click("Settings");
        g.click("Gameplay");
        for label in ["Thrusters input", "Hold to wallrun"] {
            let y = g.find(label).center().y;
            let plus = g.texts().into_iter().find(|t| t.1 == "\u{203A}" && (t.2.center().y - y).abs() < 12.0).expect("nothing to press on that row");
            g.click_at(plus.2.center(), MouseButton::Left);
        }
        assert!(g.sees("Key (V or C)") && g.settings().gameplay.hold_to_wallrun);
        for _ in 0..3 {
            g.tap(KeyCode::Escape);
        }
        assert_eq!(g.page(), Page::Closed);
        g.frames(2);
        assert!(g.player().sim.hold_to_wallrun && g.player().sim.thrusters_key);
        for key in [KeyCode::KeyC, KeyCode::KeyV] {
            g.app.world_mut().resource_mut::<Player>().sim.grounded = true;
            fly(&mut g);
            // F is for doors now, and for nothing else.
            g.tap(KeyCode::KeyF);
            g.frames(2);
            assert!(!jets(&g));
            g.tap(key);
            g.frames(2);
            assert!(jets(&g), "{key:?}");
        }
    }

    #[test]
    fn wings_have_a_gauge_that_drains() {
        use shared::loadout::{BackGear, Loadout};
        let mut g = Game::playing();
        g.app.world_mut().resource_mut::<Profile>().data.sandbox = true;
        assert!(!g.sees("WINGSUIT  [") && !g.sees("GLIDE  ["), "no wings, no gauge");
        for (back, name, full) in [(BackGear::Glider, "GLIDE  [R]", "10.0 s"), (BackGear::Wingsuit, "WINGSUIT  [R]", "12.0 s")] {
            g.app.world_mut().resource_mut::<Profile>().data.loadout = Loadout { back, ..Default::default() };
            g.app.world_mut().resource_mut::<Player>().sim.grounded = true;
            g.frames(220);
            assert!(!g.sees(name), "full wings have nothing to say");
            let mut p = g.app.world_mut().resource_mut::<Player>();
            let at = p.sim.pos + Vec3::Y * 150.0;
            p.teleport(at, 0.0);
            p.sim.vel = Vec3::new(0.0, -2.0, -22.0);
            g.frames(4);
            g.tap(KeyCode::KeyR);
            assert!(g.player().sim.flying());
            g.frames(60);
            assert!(g.sees(name) && !g.sees(full) && g.player().sim.flying());
            g.app.world_mut().resource_mut::<Player>().respawn_here();
        }
    }
}
