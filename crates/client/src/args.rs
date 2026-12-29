//! Command line.

use crate::settings::{Latency, Lighting, Preset, Sync};
use crate::upscale::Want;
use bevy::prelude::*;
use shared::DEFAULT_PORT;
use shared::climate::{HOURS, Weather};
use std::path::PathBuf;

const HELP: &str = "\
Skyline - multiplayer rooftop parkour

USAGE: client [OPTIONS]            (no options: main menu)

  --connect <ip[:port]>   Join a server straight away
  --solo                  Start a private session straight away
  --host                  Host on UDP 7777 and play
  --name <name>           Player name
  --seed <n>              City seed for solo/host
  --mode <legacy|reborn>  Game mode: Legacy city or Reborn futuristic Glass City
  --time <dawn|day|sunset|night|hour>  Hour of the day, 0 to 24
  --cycle <minutes>       Let the day go by, this long
  --weather <clear|overcast|rain|storm|snow|dynamic>
  --clock <seconds>       On the clock of the world to begin with
  --still                 Stop that clock: cars, clouds and rain stand
  --lag <ms>              Add one-way delay to test bad connections
  --bot <course 1-4>      Watch the built-in runner do a course
  --windowed <WxH>        Window size (default: borderless fullscreen)
  --shot <file.png>       Save a screenshot after a moment, then quit
  --view <x,y,z,yaw,pitch>  Fixed camera for --shot (degrees); repeat for more shots
  --at <x,y,z,yaw,pitch>  Put the runner there for --shot (degrees)
  --follow <n>            Chase another player and take n shots
  --ui <tools|pause|courses|settings|gameplay|visuals|binds|loadout|loadoutarm|loadoutback|wallrun|bounce|hang|glide|swing|slide|stash|wcb|dropdown|downshift|vault|dash|speedvault|ledgevault|monkey|monkeyhop|charge|grip|stim|pulse|wingsuit|reset|springs|jets|phase|run|glideleft|glideright|tether|anchor|axe|redirect|deck|parry|cut|upshift|canthrow|drink|scope|skydive|cable|cableset|door|roll|fall>  Open something for --shot
  --telemetry             Start with the movement readout on
  --fps                   Start with the frame rate and delay shown
  --clear                 Start with everything on the screen hidden
  --third                 Start with the camera behind the runner
  --orbit <degrees>       With --third: look at the runner from another side
  --close <metres>        With --third: how far away
  --sky-clock <seconds>   How long the wind has blown already
  --parade <x,z>          Park one of each vehicle side by side there
  --fade <body,arms>      Start with the runner this see-through, 0 to 1
  --gear <g,l,b,leg[,gs,ls]>  Wear these (numbers from 0), without saving
  --after <seconds>       When to take the screenshot
  --quality <low|medium|high|ultra>
  --bench <seconds>       Measure frame rate, print it and quit
  --soak <n>              Switch graphics modes n times, check that no memory stays behind
  --lighting <standard|traced|pathtraced>
  --upscale <off|77|67|59|50|dlaa|dlss|dlss-balanced|dlss-performance>
                          Draw the city at this share of the window, made large by FSR or
                          DLSS; add -rr for ray reconstruction. A list with commas changes
                          from one to the next every 1.5 seconds
  --latency <off|on|pacing>, --sync <immediate|mailbox|fifo>, --cap <fps>
                          For --bench and --shot, in place of the settings
  --warp <on|off>         The same for Frame Warp
  --frame-gen <on|off>    Enable or disable Native GPU 2x Frame Generation
  --fg-split              Side-by-side QA split (left: real frame, right: GPU interpolated)
  --flick <x[,y[,n]]>     A steady hand turns the mouse by this many counts a second, or
                          swings it to and fro n times a second
  --help";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Launch {
    #[default]
    Menu,
    Solo,
    Host,
    Join,
}

#[derive(Resource, Clone, Debug, Default)]
pub struct Args {
    pub launch: Launch,
    pub connect: String,
    pub name: Option<String>,
    pub seed: Option<u64>,
    pub mode: Option<shared::GameMode>,
    /// Hour of the day.
    pub hour: Option<f32>,
    pub cycle: Option<f32>,
    pub weather: Option<Weather>,
    /// Clock of the world to begin with, and whether it stands.
    pub clock: Option<f64>,
    pub still: bool,
    pub lag: u64,
    pub bot: Option<usize>,
    pub windowed: Option<UVec2>,
    pub shot: Option<PathBuf>,
    pub views: Vec<[f32; 5]>,
    /// Where to stand and look for pictures: x, y, z, yaw and pitch in degrees.
    pub at: Option<[f32; 5]>,
    pub follow: usize,
    pub ui: Option<String>,
    pub gear: Vec<u32>,
    pub telemetry: bool,
    pub fps: bool,
    pub clear: bool,
    pub third: bool,
    pub orbit: f32,
    /// Camera distance for `--third`, metres.
    pub close: Option<f32>,
    pub fade: Vec<f32>,
    /// One of each vehicle, parked side by side on the road at this place.
    pub parade: Option<[f32; 2]>,
    /// Seconds the wind has blown already.
    pub sky_clock: f32,
    pub quality: Option<Preset>,
    pub after: f32,
    pub bench: Option<f32>,
    /// Live graphics switches to make while watching the card's memory.
    pub soak: Option<usize>,
    pub lighting: Option<Lighting>,
    /// How to draw the city smaller, one after another.
    pub upscale: Vec<Want>,
    pub latency: Option<Latency>,
    /// Turn finished pictures or not, in place of the setting.
    pub warp: Option<bool>,
    /// Native GPU 2x Frame Generation override for benchmarks & QA.
    pub frame_gen: Option<bool>,
    /// Side-by-side QA split comparing real rendered frame vs GPU-interpolated frame.
    pub fg_split: bool,
    /// A steady hand on the mouse: counts a second, right and down.
    pub flick: Option<Vec3>,
    pub sync: Option<Sync>,
    pub cap: Option<u32>,
}

pub fn parse() -> Args {
    let mut a = Args { after: 4.0, ..default() };
    let mut it = std::env::args().skip(1);
    while let Some(flag) = it.next() {
        let mut value = || it.next().unwrap_or_else(|| fail(&format!("{flag} needs a value")));
        match flag.as_str() {
            "--connect" => {
                a.launch = Launch::Join;
                a.connect = value();
            }
            "--solo" => a.launch = Launch::Solo,
            "--host" => a.launch = Launch::Host,
            "--name" => a.name = Some(value()),
            "--seed" => a.seed = Some(num(&flag, &value())),
            "--mode" => {
                let v = value();
                a.mode = Some(shared::GameMode::parse(&v).unwrap_or_else(|| fail("--mode wants legacy or reborn")));
            }
            "--time" => {
                let v = value();
                a.hour = Some(match v.as_str() {
                    "dawn" => HOURS[0].1,
                    "day" => HOURS[1].1,
                    "sunset" => HOURS[2].1,
                    "night" => HOURS[3].1,
                    v => num::<f32>(&flag, v).rem_euclid(24.0),
                })
            }
            "--cycle" => a.cycle = Some(num(&flag, &value())),
            "--clock" => a.clock = Some(num(&flag, &value())),
            "--still" => a.still = true,
            "--weather" => {
                let v = value();
                a.weather = Some(Weather::ALL.into_iter().find(|w| format!("{w:?}").eq_ignore_ascii_case(&v)).unwrap_or_else(|| fail("--weather wants clear, overcast, rain, storm, snow or dynamic")));
            }
            "--lag" => a.lag = num(&flag, &value()),
            "--bot" => {
                a.bot = Some(num::<usize>(&flag, &value()).clamp(1, 4) - 1);
                if a.launch == Launch::Menu {
                    a.launch = Launch::Solo;
                }
            }
            "--windowed" => {
                let v = value();
                let (w, h) = v.split_once('x').unwrap_or_else(|| fail("--windowed wants WxH"));
                a.windowed = Some(UVec2::new(num(&flag, w), num(&flag, h)));
            }
            "--shot" => a.shot = Some(value().into()),
            "--view" => {
                let v: Vec<f32> = value().split(',').map(|p| num(&flag, p)).collect();
                a.views.push(v.try_into().unwrap_or_else(|_| fail("--view wants x,y,z,yaw,pitch")));
            }
            "--at" => {
                let v: Vec<f32> = value().split(',').map(|p| num(&flag, p)).collect();
                a.at = Some(v.try_into().unwrap_or_else(|_| fail("--at wants x,y,z,yaw,pitch")));
            }
            "--gear" => a.gear = value().split(',').map(|v| num(&flag, v)).collect(),
            "--telemetry" => a.telemetry = true,
            "--fps" => a.fps = true,
            "--clear" => a.clear = true,
            "--third" => a.third = true,
            "--orbit" => a.orbit = num::<f32>(&flag, &value()).to_radians(),
            "--close" => a.close = Some(num(&flag, &value())),
            "--parade" => {
                let v: Vec<f32> = value().split(',').map(|v| num(&flag, v)).collect();
                a.parade = Some(v.try_into().unwrap_or_else(|_| fail("--parade wants x,z")));
            }
            "--sky-clock" => a.sky_clock = num(&flag, &value()),
            "--fade" => a.fade = value().split(',').map(|v| num(&flag, v)).collect(),
            "--ui" => a.ui = Some(value()),
            "--follow" => a.follow = num(&flag, &value()),
            "--quality" => {
                let v = value();
                a.quality = Some(Preset::ALL.into_iter().find(|p| format!("{p:?}").eq_ignore_ascii_case(&v)).unwrap_or_else(|| fail("--quality wants low, medium, high or ultra")));
            }
            "--lighting" => {
                let v = value();
                a.lighting = Some(Lighting::ALL.into_iter().find(|p| format!("{p:?}").eq_ignore_ascii_case(&v)).unwrap_or_else(|| fail("--lighting wants standard, traced or pathtraced")));
            }
            "--upscale" => {
                a.upscale = value().split(',').map(|v| Want::named(v).unwrap_or_else(|| fail(&format!("--upscale: '{v}' is not one of them")))).collect();
            }
            "--latency" => {
                let v = value();
                a.latency = Some(Latency::ALL.into_iter().find(|p| format!("{p:?}").eq_ignore_ascii_case(&v)).unwrap_or_else(|| fail("--latency wants off, on or pacing")));
            }
            "--warp" => a.warp = Some(match value().as_str() {
                "on" => true,
                "off" => false,
                _ => fail("--warp wants on or off"),
            }),
            "--frame-gen" => a.frame_gen = Some(match value().as_str() {
                "on" => true,
                "off" => false,
                _ => fail("--frame-gen wants on or off"),
            }),
            "--fg-split" => a.fg_split = true,
            "--flick" => {
                let v: Vec<f32> = value().split(',').map(|v| num(&flag, v)).collect();
                a.flick = Some(Vec3::from_array([0, 1, 2].map(|k| v.get(k).copied().unwrap_or(0.0))));
            }
            "--sync" => {
                let v = value();
                a.sync = Some(Sync::ALL.into_iter().find(|p| format!("{p:?}").eq_ignore_ascii_case(&v)).unwrap_or_else(|| fail("--sync wants immediate, mailbox or fifo")));
            }
            "--cap" => a.cap = Some(num(&flag, &value())),
            "--after" => a.after = num(&flag, &value()),
            "--soak" => a.soak = Some(num(&flag, &value())),
            "--bench" => a.bench = Some(num(&flag, &value())),
            "--help" | "-h" => {
                println!("{HELP}");
                std::process::exit(0);
            }
            _ => fail(&format!("unknown option {flag}")),
        }
    }
    a
}

fn num<T: std::str::FromStr>(flag: &str, v: &str) -> T {
    v.trim().parse().unwrap_or_else(|_| fail(&format!("{flag}: '{v}' is not a number")))
}

fn fail(msg: &str) -> ! {
    eprintln!("error: {msg}\n\n{HELP}");
    std::process::exit(2);
}

impl Args {
    /// Screenshots, benchmarks and bot runs: leave the player's mouse, settings
    /// and saves alone.
    pub fn automated(&self) -> bool {
        self.shot.is_some() || self.bench.is_some() || self.soak.is_some() || !self.gear.is_empty()
    }
}

/// Address as typed by a person: port optional.
pub fn with_port(addr: &str) -> String {
    let addr = addr.trim();
    if addr.parse::<std::net::Ipv6Addr>().is_ok() {
        return format!("[{addr}]:{DEFAULT_PORT}");
    }
    if addr.contains(':') { addr.to_string() } else { format!("{addr}:{DEFAULT_PORT}") }
}

/// Per-user folder for settings, records and ghosts.
pub fn save_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .or_else(|| std::env::var_os("XDG_DATA_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| ".".into());
    base.join("skyline-parkour")
}

#[cfg(test)]
mod tests {
    #[test]
    fn ports_are_optional() {
        assert_eq!(super::with_port("10.0.0.5"), "10.0.0.5:7777");
        assert_eq!(super::with_port(" my-pc:9000 "), "my-pc:9000");
        assert_eq!(super::with_port("fd7a::1"), "[fd7a::1]:7777");
    }
}
