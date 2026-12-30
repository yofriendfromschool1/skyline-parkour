//! Player settings, kept in `config/settings.toml`.

use shared::GameMode;
use shared::climate::{HOURS, Weather};
use crate::binds::Binds;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use shared::movement::{DownshiftMode, VaultControl};
use shared::protocol::{MAX_NAME, clean};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Bumped when the meaning of a field changes; see [`Settings::parse`].
const VERSION: u32 = 4;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Preset {
    Low,
    Medium,
    High,
    #[default]
    Ultra,
}

impl Preset {
    pub const ALL: [Preset; 4] = [Preset::Low, Preset::Medium, Preset::High, Preset::Ultra];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum WindowKind {
    #[default]
    Borderless,
    Windowed,
}

/// How hard to work at getting input on screen quickly.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Latency {
    /// The usual queue of finished frames.
    Off,
    /// One frame in the queue at most.
    On,
    /// The same, and frames wait before they read input instead of after.
    #[default]
    Pacing,
}

impl Latency {
    pub const ALL: [Self; 3] = [Self::Off, Self::On, Self::Pacing];

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::On => "On (1-Frame)",
            Self::Pacing => "On + Input Pacing",
        }
    }
}

/// Where light comes from once the picture is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lighting {
    /// Shadow maps, a panorama of the city, and reflections found on screen.
    #[default]
    Standard,
    /// Hardware rays for sunlight, mirrors and one bounce.
    Traced,
    /// More of them, three bounces deep.
    PathTraced,
}

impl Lighting {
    pub const ALL: [Self; 3] = [Self::Standard, Self::Traced, Self::PathTraced];

    pub fn label(self) -> &'static str {
        match self {
            Self::Standard => "Standard (SSR + PBR)",
            Self::Traced => "Ray Traced GI (Hardware RT)",
            Self::PathTraced => "Path Traced (Experimental)",
        }
    }
}

/// Whether the city is drawn smaller than the window and made large again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Upscaling {
    #[default]
    Off,
    /// AMD FidelityFX Super Resolution 1.
    Fsr,
    /// NVIDIA DLSS Super Resolution, on GeForce RTX cards.
    Dlss,
}

impl Upscaling {
    pub const ALL: [Self; 3] = [Self::Off, Self::Fsr, Self::Dlss];

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off (Native)",
            Self::Fsr => "AMD FSR 1",
            Self::Dlss => "NVIDIA DLSS",
        }
    }
}

/// How much smaller the picture is that DLSS makes the whole one from. The shares are
/// NVIDIA's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DlssQuality {
    /// Every pixel of the window, and DLSS only smooths edges.
    Dlaa,
    #[default]
    Quality,
    Balanced,
    Performance,
}

impl DlssQuality {
    pub const ALL: [Self; 4] = [Self::Dlaa, Self::Quality, Self::Balanced, Self::Performance];

    /// Share of the window's width and height.
    pub fn scale(self) -> f32 {
        match self {
            Self::Dlaa => 1.0,
            Self::Quality => 1.0 / 1.5,
            Self::Balanced => 0.58,
            Self::Performance => 0.5,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Dlaa => "DLAA (100%)",
            Self::Quality => "Quality (67%)",
            Self::Balanced => "Balanced (58%)",
            Self::Performance => "Performance (50%)",
        }
    }
}

/// How much smaller. The shares are AMD's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpscaleQuality {
    UltraQuality,
    #[default]
    Quality,
    Balanced,
    Performance,
}

impl UpscaleQuality {
    pub const ALL: [Self; 4] = [Self::UltraQuality, Self::Quality, Self::Balanced, Self::Performance];

    /// Share of the window's width and height.
    pub fn scale(self) -> f32 {
        1.0 / match self {
            Self::UltraQuality => 1.3,
            Self::Quality => 1.5,
            Self::Balanced => 1.7,
            Self::Performance => 2.0,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::UltraQuality => "Ultra Quality (77%)",
            Self::Quality => "Quality (67%)",
            Self::Balanced => "Balanced (59%)",
            Self::Performance => "Performance (50%)",
        }
    }
}

/// How finished frames reach the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sync {
    /// At once, tearing if it has to.
    #[default]
    Immediate,
    /// The newest one at each refresh.
    Mailbox,
    /// Every one of them, one at each refresh.
    Fifo,
}

impl Sync {
    pub const ALL: [Self; 3] = [Self::Immediate, Self::Mailbox, Self::Fifo];

    pub fn label(self) -> &'static str {
        match self {
            Self::Immediate => "Off (Immediate)",
            Self::Mailbox => "Fast (Mailbox)",
            Self::Fifo => "VSync (Fifo)",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    pub server: String,
    /// 0 day, 1 sunset, 2 neon night.
    /// Older files knew three hours by number.
    #[serde(skip_serializing)]
    time_of_day: Option<usize>,
}

/// Rules and readouts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Gameplay {
    /// Active game mode: Legacy city + Legacy rules, or Reborn Glass City + Reborn physics.
    #[serde(deserialize_with = "game_mode")]
    pub mode: GameMode,
    /// `"legacy"` (straight down) or `"new"` (down and forward).
    #[serde(deserialize_with = "downshift")]
    pub downshift_mode: DownshiftMode,
    /// Only with Shock Boots on, as later versions had it.
    pub downshift_requires_boots: bool,
    /// Whether a downshift out of a coil slams straight down. Off, it is a plain one.
    pub allow_downslam: bool,
    /// The city without its clutter: no machines on the roofs, no benches in the street, and
    /// nothing of them to bump into.
    pub disable_props: bool,
    /// `"toggle"` (a key switches) or `"auto"` (by how Up is pressed).
    #[serde(deserialize_with = "vault")]
    pub vault_control: VaultControl,
    /// The compact movement readout in the corner.
    pub telemetry: bool,
    /// One tap throws the ice axe and holds on; off, the key has to be held.
    pub tap_to_ice_axe: bool,
    /// Wallruns last as long as Up is held, and letting go kicks off.
    pub hold_to_wallrun: bool,
    /// `"original"` (Crouch and Up) or `"dedicated"` (a key of their own).
    #[serde(deserialize_with = "thrusters")]
    pub thrusters_input: Thrusters,
    /// One's own best run, to run against.
    pub best_ghost: bool,
    /// And the built-in runner at the pace of a medal: `"off"`, `"gold"` or `"master"`.
    #[serde(deserialize_with = "pacer")]
    pub pacer: Pacer,
}

/// Who sets the pace in time trials.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Pacer {
    Off,
    #[default]
    Gold,
    Master,
}

impl Pacer {
    pub const ALL: [Self; 3] = [Self::Off, Self::Gold, Self::Master];

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Gold => "Gold pace",
            Self::Master => "Master pace",
        }
    }

    pub fn medal(self) -> Option<shared::pace::Medal> {
        match self {
            Self::Off => None,
            Self::Gold => Some(shared::pace::Medal::Gold),
            Self::Master => Some(shared::pace::Medal::Master),
        }
    }

    fn word(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Gold => "gold",
            Self::Master => "master",
        }
    }
}

fn pacer<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Pacer, D::Error> {
    forgiving(d, &Pacer::ALL, Pacer::word)
}

/// What fires the thrusters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Thrusters {
    #[default]
    Original,
    /// The right-leg key, or the one bound to nothing else.
    Dedicated,
}

impl Thrusters {
    pub const ALL: [Self; 2] = [Self::Original, Self::Dedicated];

    fn word(self) -> &'static str {
        match self {
            Self::Original => "original",
            Self::Dedicated => "dedicated",
        }
    }
}

/// One misspelt word must not cost someone the rest of their settings.
fn forgiving<'de, D: serde::Deserializer<'de>, T: Copy + Default>(d: D, all: &[T], name: fn(T) -> &'static str) -> Result<T, D::Error> {
    let word = String::deserialize(d)?;
    Ok(all.iter().copied().find(|m| name(*m).eq_ignore_ascii_case(word.trim())).unwrap_or_default())
}
fn game_mode<'de, D: serde::Deserializer<'de>>(d: D) -> Result<GameMode, D::Error> {
    forgiving(d, &GameMode::ALL, |m| if m == GameMode::Reborn { "reborn" } else { "legacy" })
}
fn downshift<'de, D: serde::Deserializer<'de>>(d: D) -> Result<DownshiftMode, D::Error> {
    forgiving(d, &DownshiftMode::ALL, DownshiftMode::label)
}
fn thrusters<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Thrusters, D::Error> {
    forgiving(d, &Thrusters::ALL, Thrusters::word)
}
fn vault<'de, D: serde::Deserializer<'de>>(d: D) -> Result<VaultControl, D::Error> {
    // The word in the file, which the menu may put differently.
    forgiving(d, &VaultControl::ALL, |v| if v == VaultControl::Auto { "auto" } else { "toggle" })
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Controls {
    /// Degrees of turn per 100 mouse counts.
    pub sensitivity: f32,
    pub invert_y: bool,
    /// Sweep the camera through a quickturn instead of snapping.
    pub smooth_quickturn: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct View {
    pub fov: f32,
    /// Field of view at full speed.
    pub fov_max: f32,
    pub roll: f32,
    pub bob: f32,
    /// Landing dips and impact kicks.
    pub shake: f32,
}

/// How much of the player's own runner is on screen.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Visuals {
    /// 0 solid, 1 invisible: the body seen when looking down.
    pub body_transparency: f32,
    /// The same for arms, gloves and whatever is on them.
    pub arms_transparency: f32,
    pub first_person_body: bool,
    /// Watch the runner from behind instead.
    pub third_person: bool,
    /// Frames a second and the delay to the screen, in the corner.
    pub show_fps: bool,
    /// Milliseconds of climb boosts and rolls under the crosshair.
    pub timing: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Audio {
    pub master: f32,
    pub wind: f32,
    pub sfx: f32,
    /// The pocket radio.
    pub radio: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Graphics {
    pub preset: Preset,
    pub lighting: Lighting,
    pub upscaling: Upscaling,
    pub upscale_quality: UpscaleQuality,
    pub dlss_quality: DlssQuality,
    /// With DLSS and rays: NVIDIA's network cleans the rays' noise in place of our passes.
    pub ray_reconstruction: bool,
    pub window: WindowKind,
    pub resolution: [u32; 2],
    pub sync: Sync,
    pub low_latency: Latency,
    /// Turn the finished picture to where the mouse is by then.
    pub frame_warp: bool,
    /// Older files said only yes or no.
    #[serde(skip_serializing)]
    vsync: Option<bool>,
    /// 0 means no limit.
    pub fps_cap: u32,
}

#[derive(Resource, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub version: u32,
    pub player: Profile,
    pub gameplay: Gameplay,
    pub controls: Controls,
    pub view: View,
    pub visuals: Visuals,
    pub audio: Audio,
    pub graphics: Graphics,
    pub environment: Environment,
    pub binds: Binds,
}

/// Hour and weather, for a game of one's own.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Environment {
    /// 0 to 24.
    pub hour: f32,
    /// Let the day go by, in this many minutes.
    pub cycle: bool,
    pub day_minutes: f32,
    pub weather: Weather,
    /// Opt-in real-world local clock & live weather sync (default Off).
    pub live_sync: bool,
    /// Explicit user permission for HTTPS weather lookups (zero requests while false).
    pub live_weather_consent: bool,
    /// Optional explicit opt-in to coarse IP-based city detection.
    pub live_ip_geo: bool,
    /// Optional manually entered city or ZIP code for Open-Meteo geocoding.
    pub live_city_query: String,
    pub live_lat: Option<f32>,
    pub live_lon: Option<f32>,
    pub live_label: String,
}

impl Default for Environment {
    fn default() -> Self {
        Self {
            hour: HOURS[1].1,
            cycle: false,
            day_minutes: 20.0,
            weather: Weather::Clear,
            live_sync: false,
            live_weather_consent: false,
            live_ip_geo: false,
            live_city_query: String::new(),
            live_lat: None,
            live_lon: None,
            live_label: String::new(),
        }
    }
}

/// Minutes a day may take.
pub const DAY_MINUTES: [f32; 6] = [3.0, 6.0, 12.0, 20.0, 40.0, 60.0];

impl Default for Profile {
    fn default() -> Self {
        Self { name: "Runner".into(), server: "127.0.0.1".into(), time_of_day: None }
    }
}
impl Default for Gameplay {
    fn default() -> Self {
        Self { mode: GameMode::default(), downshift_mode: DownshiftMode::default(), downshift_requires_boots: false, allow_downslam: true, disable_props: false, vault_control: VaultControl::default(), telemetry: false, tap_to_ice_axe: true, hold_to_wallrun: false, thrusters_input: Thrusters::default(), best_ghost: true, pacer: Pacer::default() }
    }
}
impl Default for Controls {
    fn default() -> Self {
        Self { sensitivity: 6.0, invert_y: false, smooth_quickturn: false }
    }
}
impl Default for View {
    fn default() -> Self {
        Self { fov: 95.0, fov_max: 114.0, roll: 1.0, bob: 1.0, shake: 1.0 }
    }
}
impl Default for Visuals {
    fn default() -> Self {
        Self { body_transparency: 0.0, arms_transparency: 0.0, first_person_body: true, third_person: false, show_fps: false, timing: true }
    }
}
impl Default for Audio {
    fn default() -> Self {
        Self { master: 0.7, wind: 1.0, sfx: 1.0, radio: 0.6 }
    }
}
impl Default for Graphics {
    fn default() -> Self {
        Self { preset: Preset::Ultra, lighting: Lighting::default(), upscaling: Upscaling::default(), upscale_quality: UpscaleQuality::default(), dlss_quality: DlssQuality::default(), ray_reconstruction: true, window: WindowKind::Borderless, resolution: [1920, 1080], sync: Sync::Immediate, low_latency: Latency::default(), frame_warp: true, vsync: None, fps_cap: 0 }
    }
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            version: VERSION,
            player: Profile::default(),
            gameplay: Gameplay::default(),
            controls: Controls::default(),
            view: View::default(),
            visuals: Visuals::default(),
            audio: Audio::default(),
            environment: Environment::default(),
            graphics: Graphics::default(),
            binds: Binds::default(),
        }
    }
}

pub const RESOLUTIONS: [[u32; 2]; 6] = [[1280, 720], [1600, 900], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160]];
pub const FPS_CAPS: [u32; 9] = [0, 60, 90, 120, 144, 165, 240, 360, 540];

/// The game folder: where the workspace (or a `config` folder) is, looking up
/// from the working directory and then from the program itself.
pub fn home() -> PathBuf {
    let cwd = std::env::current_dir().unwrap_or_else(|_| ".".into());
    let exe = std::env::current_exe().unwrap_or_default();
    let is_home = |p: &&Path| p.join("config").is_dir() || p.join("Cargo.lock").is_file();
    cwd.ancestors().take(4).find(is_home).or_else(|| exe.ancestors().skip(1).take(4).find(is_home)).unwrap_or(&cwd).to_path_buf()
}

/// Keep a number inside its range, falling back when a file holds nonsense.
fn fit(v: &mut f32, lo: f32, hi: f32, default: f32) {
    *v = if v.is_finite() { v.clamp(lo, hi) } else { default };
}

impl Settings {
    pub fn file() -> PathBuf {
        home().join("config").join("settings.toml")
    }

    /// Read a settings file of any version.
    pub fn parse(text: &str) -> Result<Self, toml::de::Error> {
        /// Just enough to tell how old it is and what somebody chose.
        #[derive(Deserialize)]
        struct Head {
            version: Option<u32>,
            #[serde(default)]
            binds: BTreeMap<String, Vec<String>>,
        }
        let mut s: Self = toml::from_str(text)?;
        let head: Head = toml::from_str(text)?;
        if head.version.is_some_and(|v| v <= 2) {
            s.binds = Binds::from_v2(&head.binds);
        }
        if head.version.is_none_or(|v| v <= 3) {
            s.binds.make_room_for_interact(&head.binds);
        }
        s.version = VERSION;
        s.repair();
        Ok(s)
    }

    pub fn to_toml(&self) -> String {
        toml::to_string_pretty(self).expect("settings are plain data")
    }

    /// Force every value into its legal range.
    pub fn repair(&mut self) {
        let d = Self::default();
        self.player.name = clean(&self.player.name, MAX_NAME);
        if self.player.name.is_empty() {
            self.player.name = d.player.name;
        }
        self.player.server = self.player.server.chars().filter(|c| !c.is_control()).take(64).collect();
        if let Some(k) = self.player.time_of_day.take() {
            self.environment.hour = HOURS[1 + k % 3].1;
        }
        let e = &mut self.environment;
        e.hour = if e.hour.is_finite() { e.hour.rem_euclid(24.0) } else { d.environment.hour };
        fit(&mut e.day_minutes, 1.0, 240.0, d.environment.day_minutes);
        e.live_city_query = e.live_city_query.trim().chars().filter(|c| !c.is_control()).take(64).collect();
        e.live_label = e.live_label.chars().filter(|c| !c.is_control()).take(64).collect();
        e.live_lat = e.live_lat.filter(|v| v.is_finite()).map(|v| v.clamp(-85.0, 85.0));
        e.live_lon = e.live_lon.filter(|v| v.is_finite()).map(|v| v.clamp(-180.0, 180.0));
        fit(&mut self.controls.sensitivity, 0.5, 40.0, d.controls.sensitivity);
        fit(&mut self.view.fov, 60.0, 120.0, d.view.fov);
        fit(&mut self.view.fov_max, 60.0, 140.0, d.view.fov_max);
        self.view.fov_max = self.view.fov_max.max(self.view.fov);
        for v in [&mut self.view.roll, &mut self.view.bob, &mut self.view.shake] {
            fit(v, 0.0, 1.5, 1.0);
        }
        for v in [&mut self.visuals.body_transparency, &mut self.visuals.arms_transparency] {
            fit(v, 0.0, 1.0, 0.0);
        }
        fit(&mut self.audio.master, 0.0, 1.0, d.audio.master);
        for v in [&mut self.audio.wind, &mut self.audio.sfx, &mut self.audio.radio] {
            fit(v, 0.0, 1.5, 1.0);
        }
        let g = &mut self.graphics;
        if g.vsync.take() == Some(true) {
            g.sync = Sync::Fifo;
        }
        g.resolution = [g.resolution[0].clamp(640, 7680), g.resolution[1].clamp(360, 4320)];
        if g.fps_cap != 0 {
            g.fps_cap = g.fps_cap.clamp(30, 1000);
        }
    }

    /// The first release kept `key=value` lines in the per-user folder.
    fn from_v1(text: &str) -> Self {
        let mut s = Self::default();
        for (k, v) in text.lines().filter_map(|l| l.split_once('=')) {
            let v = v.trim();
            let num = |old: f32| v.parse::<f32>().unwrap_or(old);
            match k.trim() {
                "name" => s.player.name = v.into(),
                "address" => s.player.server = v.into(),
                "sensitivity" => s.controls.sensitivity = num(6.0),
                "fov" => {
                    s.view.fov = num(95.0);
                    s.view.fov_max = s.view.fov + 19.0;
                }
                "volume" => s.audio.master = num(0.7),
                // One slider became three.
                "shake" => (s.view.roll, s.view.bob, s.view.shake) = (num(1.0), num(1.0), num(1.0)),
                "vsync" => s.graphics.vsync = Some(v == "true"),
                "time" => s.player.time_of_day = v.parse().ok(),
                _ => {}
            }
        }
        s.repair();
        s
    }

    pub fn load() -> Self {
        let file = Self::file();
        match std::fs::read_to_string(&file) {
            Ok(text) => Self::parse(&text).unwrap_or_else(|e| {
                // Never throw away something a person edited: keep it beside the new one.
                let aside = file.with_extension("broken.toml");
                let _ = std::fs::rename(&file, &aside);
                eprintln!("settings.toml could not be read ({e}); kept as {} and using defaults", aside.display());
                Self::default()
            }),
            Err(_) => std::fs::read_to_string(crate::args::save_dir().join("settings.txt")).map_or_else(|_| Self::default(), |t| Self::from_v1(&t)),
        }
    }

    pub fn save(&self) {
        let file = Self::file();
        let result = std::fs::create_dir_all(file.parent().expect("file has a folder")).and_then(|()| {
            // Write beside, then swap in, so a crash cannot leave half a file.
            let part = file.with_extension("part");
            std::fs::write(&part, self.to_toml())?;
            std::fs::rename(&part, &file)
        });
        if let Err(e) = result {
            warn!("settings not saved: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::binds::{Action, Bind};

    #[test]
    fn a_file_from_the_days_of_frame_generation_still_reads() {
        let mut s = Settings::default();
        s.graphics.frame_warp = false;
        let old = s.to_toml().replace("[graphics]\n", "[graphics]\nframe_gen = true\n");
        assert!(old.contains("frame_gen = true"));
        assert_eq!(Settings::parse(&old).unwrap(), s);
    }

    #[test]
    fn everything_survives_a_round_trip() {
        let mut s = Settings::default();
        s.player.name = "Nova \"K\" = 1".into();
        s.controls.sensitivity = 11.5;
        s.view.fov_max = 125.0;
        s.graphics = Graphics { preset: Preset::Medium, window: WindowKind::Windowed, resolution: [2560, 1440], sync: Sync::Mailbox, low_latency: Latency::On, fps_cap: 165, ..default() };
        s.binds.set(Action::Quickturn180, 1, Bind::Mouse(MouseButton::Forward));
        s.repair();
        let text = s.to_toml();
        assert!(text.contains("Quickturn180 = [") && text.contains("MouseForward"), "{text}");
        assert_eq!(Settings::parse(&text).unwrap(), s);
    }

    #[test]
    fn partial_and_older_files_get_defaults_for_the_rest() {
        let s = Settings::parse("[view]\nfov = 80\nremoved_option = 3\n[binds]\nChat = [\"Y\"]\n").unwrap();
        assert_eq!(s.view.fov, 80.0);
        assert_eq!(s.view.bob, 1.0);
        assert_eq!(s.binds.text(Action::Chat), "Y");
        assert_eq!(s.binds.text(Action::MoveForward), "W");
        assert_eq!(s.version, VERSION);
        assert_eq!(Settings::parse("").unwrap(), Settings::default());
    }

    #[test]
    fn nonsense_is_pulled_into_range() {
        let s = Settings::parse(
            "[controls]\nsensitivity = nan\n[view]\nfov = 900\nfov_max = 10\n[audio]\nmaster = -3\n[graphics]\nresolution = [1, 1]\nfps_cap = 7\n[player]\nname = \"  \"\ntime_of_day = 8\n",
        )
        .unwrap();
        assert_eq!(s.controls.sensitivity, 6.0);
        assert_eq!((s.view.fov, s.view.fov_max), (120.0, 120.0));
        assert_eq!(s.audio.master, 0.0);
        assert_eq!(s.graphics.resolution, [640, 360]);
        assert_eq!(s.graphics.fps_cap, 30);
        assert_eq!(s.player.name, "Runner");
        assert_eq!(s.environment.hour, 0.0);
        assert!(Settings::parse("this is not toml").is_err());
    }

    #[test]
    fn visuals_are_kept_and_kept_in_range() {
        let mut s = Settings::default();
        assert_eq!((s.visuals.body_transparency, s.visuals.first_person_body, s.visuals.third_person), (0.0, true, false));
        s.visuals = Visuals { body_transparency: 0.4, arms_transparency: 1.0, first_person_body: false, third_person: true, show_fps: true, timing: false };
        assert_eq!(Settings::parse(&s.to_toml()).unwrap(), s);
        let odd = Settings::parse("[visuals]\nbody_transparency = 7\narms_transparency = nan\n").unwrap();
        assert_eq!((odd.visuals.body_transparency, odd.visuals.arms_transparency), (1.0, 0.0));
    }

    #[test]
    fn vault_control_is_kept_as_a_plain_word() {
        assert_eq!(Settings::default().gameplay.vault_control, VaultControl::Toggle);
        for (c, line) in [(VaultControl::Toggle, "vault_control = \"toggle\""), (VaultControl::Auto, "vault_control = \"auto\"")] {
            let s = Settings { gameplay: Gameplay { vault_control: c, ..default() }, ..default() };
            assert!(s.to_toml().contains(line), "{}", s.to_toml());
            assert_eq!(Settings::parse(&s.to_toml()).unwrap(), s);
        }
        assert_eq!(Settings::parse("[gameplay]\nvault_control = \"AUTO\"\n").unwrap().gameplay.vault_control, VaultControl::Auto);
        assert_eq!(Settings::parse("[gameplay]\nvault_control = \"what\"\n").unwrap().gameplay, Gameplay::default());
    }

    #[test]
    fn wallrun_and_thruster_keys_are_kept() {
        let d = Settings::default().gameplay;
        assert_eq!((d.hold_to_wallrun, d.thrusters_input), (false, Thrusters::Original));
        let s = Settings { gameplay: Gameplay { hold_to_wallrun: true, thrusters_input: Thrusters::Dedicated, ..default() }, ..default() };
        let text = s.to_toml();
        assert!(text.contains("hold_to_wallrun = true") && text.contains("thrusters_input = \"dedicated\""), "{text}");
        assert_eq!(Settings::parse(&text).unwrap(), s);
        assert_eq!(Settings::parse("[gameplay]\nthrusters_input = \"sideways\"\n").unwrap().gameplay, d);
    }

    #[test]
    fn downshift_rules_are_kept_as_a_plain_word() {
        assert_eq!(Settings::default().gameplay.downshift_mode, DownshiftMode::Legacy);
        for (mode, line) in [(DownshiftMode::Legacy, "downshift_mode = \"legacy\""), (DownshiftMode::New, "downshift_mode = \"new\"")] {
            let s = Settings { gameplay: Gameplay { downshift_mode: mode, telemetry: true, ..default() }, ..default() };
            let text = s.to_toml();
            assert!(text.contains("[gameplay]") && text.contains(line), "{text}");
            assert_eq!(Settings::parse(&text).unwrap().gameplay, s.gameplay);
        }
        // Typed by hand, and files from before the setting existed.
        assert_eq!(Settings::parse("[gameplay]\ndownshift_mode = \"New\"\n").unwrap().gameplay.downshift_mode, DownshiftMode::New);
        let odd = Settings::parse("[gameplay]\ndownshift_mode = \"nwe\"\n[view]\nfov = 80\n").unwrap();
        assert_eq!((odd.gameplay.downshift_mode, odd.view.fov), (DownshiftMode::Legacy, 80.0));
        assert_eq!(Settings::parse("[view]\nfov = 80\n").unwrap().gameplay, Gameplay::default());
        // No gear needed unless asked for.
        assert!(!Settings::default().gameplay.downshift_requires_boots);
        assert!(Settings::default().to_toml().contains("downshift_requires_boots = false"));
        assert!(Settings::parse("[gameplay]\ndownshift_requires_boots = true\n").unwrap().gameplay.downshift_requires_boots);
    }

    #[test]
    fn live_time_and_weather_settings_persist_across_round_trip() {
        let mut s = Settings::default();
        s.environment.live_sync = true;
        s.environment.live_weather_consent = true;
        s.environment.live_ip_geo = false;
        s.environment.live_city_query = "Seattle, WA".into();
        s.environment.live_lat = Some(47.6062);
        s.environment.live_lon = Some(-122.3321);
        s.environment.live_label = "Seattle, US".into();
        let text = s.to_toml();
        let back = Settings::parse(&text).unwrap();
        assert_eq!(back.environment, s.environment);
        assert!(back.environment.live_sync && back.environment.live_weather_consent);
    }

    /// The setting must reach the controller, not just the file.
    #[test]
    fn the_file_on_disk_round_trips() {
        let dir = std::env::temp_dir().join(format!("skyline-settings-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("settings.toml");
        let mut s = Settings::default();
        s.gameplay.downshift_mode = DownshiftMode::New;
        std::fs::write(&file, s.to_toml()).unwrap();
        assert_eq!(Settings::parse(&std::fs::read_to_string(&file).unwrap()).unwrap(), s);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A real file from before Charge, Down and Crouch were told apart, with a few
    /// things already moved by hand.
    #[test]
    fn version_2_files_migrate_and_keep_everything_else() {
        let old = "version = 2\n[player]\nname = \"Kes\"\n[gameplay]\ndownshift_mode = \"new\"\ntelemetry = true\n[view]\nfov = 100.0\n[binds]\n\
            UpMovement = [\"Space\"]\nCharge = [\"MouseMiddle\"]\nCrouch = [\"LeftControl\", \"C\"]\nUseLeftArmGear = [\"E\"]\nUseBackGear = [\"R\"]\n\
            Quickturn180 = [\"Q\", \"MouseBack\"]\nGearLoadout = [\"Tab\"]\nWalk = [\"LeftAlt\"]\n";
        let s = Settings::parse(old).unwrap();
        assert_eq!(s.binds, Binds::default());
        assert_eq!((s.version, s.player.name.as_str(), s.view.fov), (VERSION, "Kes", 100.0));
        assert_eq!((s.gameplay.downshift_mode, s.gameplay.telemetry), (DownshiftMode::New, true));
        // Written back it is an ordinary file of today, which is left alone from then on.
        let text = s.to_toml();
        assert!(text.contains("version = 4") && text.contains("DownMovement = [\"LeftShift\"]") && text.contains("Loadout = [\"Tab\"]"), "{text}");
        assert!(!text.contains("GearLoadout"));
        assert_eq!(Settings::parse(&text).unwrap(), s);
        let mut mine = s.clone();
        mine.binds.set(Action::Charge, 0, Bind::Key(KeyCode::KeyF));
        mine.binds.set(Action::Quickturn180, 0, Bind::Key(KeyCode::KeyX));
        assert_eq!(Settings::parse(&mine.to_toml()).unwrap(), mine);
    }

    /// Doors came with version 4, on the key the thrusters had.
    #[test]
    fn version_3_files_make_room_for_the_key_that_opens_doors() {
        let v3 = |binds: &str| Settings::parse(&format!("version = 3\n[gameplay]\nthrusters_input = \"dedicated\"\n[binds]\n{binds}")).unwrap();
        // As every untouched file has them.
        let s = v3("Crouch = [\"LeftControl\", \"C\"]\nThrusters = [\"F\"]\nUseLeftArmGear = [\"E\"]\nUseRightLeg = [\"V\"]\nUseLeftLeg = [\"X\"]\n");
        assert_eq!([Action::Interact, Action::Thrusters, Action::Crouch, Action::UseLeftArmGear].map(|a| s.binds.text(a)), ["F", "C", "LeftControl", "E"]);
        assert_eq!(s.binds, Binds::default());
        // Thrusters on a key of somebody's own stay there, and C goes on crouching.
        let s = v3("Crouch = [\"LeftControl\", \"C\"]\nThrusters = [\"Z\"]\n");
        assert_eq!([Action::Interact, Action::Thrusters, Action::Crouch].map(|a| s.binds.text(a)), ["F", "Z", "LeftControl / C"]);
        // F given to something else: doors get another key, never one that is taken.
        let s = v3("Charge = [\"F\"]\nThrusters = [\"MouseForward\"]\n");
        assert_eq!(s.binds.text(Action::Charge), "F");
        assert!(s.binds.get(Action::Interact).len() == 1 && s.binds.owner(s.binds.get(Action::Interact)[0]) == Some(Action::Interact), "{}", s.binds.text(Action::Interact));
        // C on something of one's own: then the right-leg key fires the thrusters.
        let s = v3("Chat = [\"C\"]\nCrouch = [\"LeftControl\"]\nThrusters = [\"F\"]\n");
        assert_eq!([Action::Chat, Action::Interact, Action::Thrusters].map(|a| s.binds.text(a)), ["C", "F", "unbound"]);
        // Nobody ever shares a key, and it happens only once.
        for a in Action::ALL {
            assert!(s.binds.get(*a).iter().all(|k| s.binds.owner(*k) == Some(*a)));
        }
        assert_eq!(Settings::parse(&s.to_toml()).unwrap(), s);
    }

    #[test]
    fn the_new_switches_are_kept_and_start_as_things_were() {
        let d = Settings::default().gameplay;
        assert!(d.allow_downslam && !d.disable_props);
        let s = Settings { gameplay: Gameplay { allow_downslam: false, disable_props: true, ..default() }, ..default() };
        let text = s.to_toml();
        assert!(text.contains("allow_downslam = false") && text.contains("disable_props = true"), "{text}");
        assert_eq!(Settings::parse(&text).unwrap(), s);
        assert_eq!(Settings::parse("version = 3\n[gameplay]\ntelemetry = true\n").unwrap().gameplay, Gameplay { telemetry: true, ..default() });
    }

    #[test]
    fn first_release_settings_are_carried_over() {
        let s = Settings::from_v1("name=Kes\naddress=10.0.0.9\nsensitivity=9\nfov=100\nvolume=0.4\nshake=0.5\nvsync=true\ntime=1\n");
        assert_eq!((s.player.name.as_str(), s.player.server.as_str(), s.environment.hour), ("Kes", "10.0.0.9", 18.95));
        assert_eq!((s.controls.sensitivity, s.view.fov, s.audio.master), (9.0, 100.0, 0.4));
        assert_eq!((s.view.roll, s.view.bob, s.view.shake), (0.5, 0.5, 0.5));
        assert_eq!(s.graphics.sync, Sync::Fifo);
        // So did the third version.
        let old = |v: &str| Settings::parse(&format!("version = 3\n[graphics]\nvsync = {v}\nfps_cap = 120\n")).unwrap().graphics;
        assert_eq!((old("true").sync, old("false").sync, old("true").fps_cap), (Sync::Fifo, Sync::Immediate, 120));
        assert!(!s.to_toml().contains("vsync"));
        assert_eq!(s.binds, Binds::default());
    }
}
