//! Command line and saved settings.

use bevy::prelude::*;
use shared::DEFAULT_PORT;
use std::path::PathBuf;

const HELP: &str = "\
Skyline - multiplayer rooftop parkour

USAGE: client [OPTIONS]            (no options: main menu)

  --connect <ip[:port]>   Join a server straight away
  --solo                  Start a private session straight away
  --host                  Host on UDP 7777 and play
  --name <name>           Player name
  --seed <n>              City seed for solo/host
  --time <day|sunset|night>
  --lag <ms>              Add one-way delay to test bad connections
  --bot <course 1-4>      Watch the built-in runner do a course
  --windowed <WxH>        Window size (default: borderless fullscreen)
  --shot <file.png>       Save a screenshot after a moment, then quit
  --view <x,y,z,yaw,pitch>  Fixed camera for --shot (degrees); repeat for more shots
  --follow <n>            Chase another player and take n shots
  --ui <tools|pause|courses|settings|swing>  Open something for --shot
  --after <seconds>       When to take the screenshot
  --bench <seconds>       Measure frame rate, print it and quit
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
    pub time: Option<usize>,
    pub lag: u64,
    pub bot: Option<usize>,
    pub windowed: Option<UVec2>,
    pub shot: Option<PathBuf>,
    pub views: Vec<[f32; 5]>,
    pub follow: usize,
    pub ui: Option<String>,
    pub after: f32,
    pub bench: Option<f32>,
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
            "--time" => {
                a.time = Some(match value().as_str() {
                    "day" => 0,
                    "sunset" => 1,
                    "night" => 2,
                    v => fail(&format!("--time: '{v}' is not day, sunset or night")),
                })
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
            "--ui" => a.ui = Some(value()),
            "--follow" => a.follow = num(&flag, &value()),
            "--after" => a.after = num(&flag, &value()),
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

#[derive(Resource, Clone, Debug, PartialEq)]
pub struct Settings {
    pub name: String,
    pub address: String,
    /// Degrees of turn per 100 mouse counts.
    pub sensitivity: f32,
    pub fov: f32,
    pub volume: f32,
    pub shake: f32,
    pub vsync: bool,
    pub time: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            name: "Runner".into(),
            address: "127.0.0.1".into(),
            sensitivity: 6.0,
            fov: 95.0,
            volume: 0.7,
            shake: 1.0,
            vsync: false,
            time: 0,
        }
    }
}

impl Settings {
    fn file() -> PathBuf {
        save_dir().join("settings.txt")
    }

    pub fn load() -> Self {
        let mut s = Self::default();
        for line in std::fs::read_to_string(Self::file()).unwrap_or_default().lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            let f = |lo: f32, hi: f32, d: f32| v.parse::<f32>().ok().filter(|x| x.is_finite()).map_or(d, |x| x.clamp(lo, hi));
            match k {
                "name" => s.name = shared::protocol::clean(v, shared::protocol::MAX_NAME),
                "address" => s.address = v.chars().take(64).collect(),
                "sensitivity" => s.sensitivity = f(0.5, 40.0, s.sensitivity),
                "fov" => s.fov = f(60.0, 120.0, s.fov),
                "volume" => s.volume = f(0.0, 1.0, s.volume),
                "shake" => s.shake = f(0.0, 1.5, s.shake),
                "vsync" => s.vsync = v == "true",
                "time" => s.time = v.parse().unwrap_or(0) % 3,
                _ => {}
            }
        }
        s
    }

    pub fn save(&self) {
        let text = format!(
            "name={}\naddress={}\nsensitivity={}\nfov={}\nvolume={}\nshake={}\nvsync={}\ntime={}\n",
            self.name, self.address, self.sensitivity, self.fov, self.volume, self.shake, self.vsync, self.time
        );
        let _ = std::fs::create_dir_all(save_dir());
        if let Err(e) = std::fs::write(Self::file(), text) {
            warn!("settings not saved: {e}");
        }
    }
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
