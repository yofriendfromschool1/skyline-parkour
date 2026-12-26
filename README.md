# Skyline

First-person rooftop parkour for one or many players. Run, vault, wallrun, dash
and climb across a 1.2 km city that is generated from a seed, with real UDP
multiplayer. Everything in it (city, textures, sky, characters, brands, sound) is
made by code in this repository; there are no asset files and nothing is taken
from another game.

![Looking down a canyon in Neon Night](docs/night.jpg)
![Two players in Wallrun Alley at sunset](docs/multiplayer.jpg)

## Play

You need a current stable [Rust toolchain](https://rustup.rs) and a GPU with
Vulkan, DirectX 12 or Metal. The first build takes a few minutes; after that
changes rebuild in seconds.

```sh
cargo run --release -p client
```

That opens the main menu. To skip it:

| Command (after `cargo run --release -p client --`) | What it does |
|---|---|
| `--solo` | Private session, straight in |
| `--host` | Host on UDP 7777 and play on it |
| `--connect 192.168.1.20` | Join a server (`:7777` is assumed) |
| `--name Nova` | Your name |
| `--windowed 1600x900` | Window instead of fullscreen |
| `--quality high` | `low`, `medium`, `high` or `ultra`, for this run only |
| `--bot 2` | Watch the built-in runner do course 1-4 |
| `--seed 7` | A different city (solo and host) |
| `--lag 100` | Add 100 ms each way, to try a bad connection |

`--help` lists the rest.

## Play with friends

**1. Someone runs a server.** Either choose *Host a game* in the menu, or run
the headless one, which needs no graphics card:

```sh
cargo run --release -p server
# options: --bind 0.0.0.0:7777  --seed 2026  --hz 60  --max 32  --board <file>
```

**2. Everyone else joins** with *Join a game* in the menu, or:

```sh
cargo run --release -p client -- --connect <address>
```

- **Same network:** use the host's LAN address (`ipconfig` on Windows, `ip a` on
  Linux).
- **Over the internet with [Tailscale](https://tailscale.com):** install it on
  both machines, join the same tailnet, and use the host's `100.x.y.z` address
  or machine name. No port forwarding.
- **Over the internet without it:** forward UDP 7777 to the host.

The first time, Windows asks whether to allow the server through the firewall:
say yes. To check a server is reachable without starting the game:

```sh
cargo run --release -p server --example ping -- <address>
```

Everyone gets the host's city automatically, and everyone needs the same version
of the game. The server keeps leaderboards in `skyline-leaderboard.tsv`.

## Controls

Every key can be changed under *Settings, Keybinds*, with two inputs per action.

| Key | Action |
|---|---|
| `W A S D`, mouse | Run and look |
| `Space` | Jump; hold at a wall to climb or wallrun |
| `Shift` | Charge: a faster sprint that costs stamina; tap just before landing to roll |
| `Shift` + `Space` | Long jump. Standing still: static long jump |
| `Ctrl` or `C` | Crouch, slide; in the air, coil your legs up |
| `E` | Left-arm gear |
| `Q` | Back or leg gear |
| `R` or mouse back | Quickturn |
| `Tab` | Loadout |
| `Backspace` | Respawn at the last safe spot, or the last ring |
| `F4` | Restart the current or nearest time trial |
| `Alt` | Walk |
| `T` | Chat |
| `F1` | Tools: FPS, ping, position, live tuning, teleports |
| `F2` | Day, Sunset, Neon Night |
| `=` | Velocity readout |
| `Esc` | Menu |

## Moves

Speeds are measured by the test suite. A plain run is 9.8 m/s.

| Move | How | Worth |
|---|---|---|
| **Long jump** | `Shift` + `Space` while running | 10.4 m, against 7.3 m for a normal jump |
| **Static long jump** | `Shift` + `Space` standing still | 7.7 m from nothing |
| **Coil** | `Ctrl` in the air, once per jump | Lifts your feet 0.6 m over an edge |
| **Vault** | Run into anything waist high | Keeps your speed |
| **Speed vault** | Reach the vault at 9 m/s or more | Out faster; tap `Ctrl` for a slide that always kicks |
| **Dash vault** | Press `Space` during a vault | A burst of speed and some height |
| **Wall climb** | Hold `Space` facing a wall | 4.6 m up, once per wall |
| **Climb boost (WCB)** | While climbing, turn away and press `Space` | Another 2.8 m and well out. A quick flick gives a clean boost |
| **Double WCB** | Boost into the opposite wall, climb, repeat | Up a whole shaft on one stamina bar |
| **Wallrun** | Jump along a wall, `Space` held | 18 m, once per side until you land |
| **Double wallrun** | Quickturn in a wallrun | Straight back along the same wall |
| **Wall kick** | `Space` late in a wallrun | Launches you where you look |
| **Dropdown** | Back over a roof edge holding `Ctrl` | Hang from the edge |
| **Slide** | `Ctrl` at speed | Under pipes, faster downhill |
| **Roll** | Tap `Shift` just before landing | No damage, no lost speed |

**Dashes** happen early in a wallrun (0.16 to 0.62 s in; the crosshair shows a
closing ring): turn a little away from the wall and press `Space`. What you did
before decides how good it is.

| Dash | Set-up | Speed |
|---|---|---|
| **Wallrun dash** | Just the wallrun | 11.0 to 15.6 m/s |
| **Coil dash** | Coil into a long jump first | 16.4 to 21.5 m/s |
| **Drop dash** | Fall onto the wall | 13.4 to 22.3 m/s |
| **Springboard dash** | Run into a launch pad with `Shift` held | 9.8 to 18.3 m/s |
| **Dropdown chain** | Dropdown, static jump, wallrun, dash, vault, slide | up to 23.6 m/s |

There is no speed cap on a dash chain; each step just adds less the faster you
already are.

**Falling.** Up to about 4.5 m is free. Past that you need a roll, or you
stagger and get hurt; past about 18 m without one you are out and restart from
the last roof. A well-timed roll survives drops of up to about 48 m. Blue mats
catch anything.

**Flow.** Different moves in a row fill the meter; repeating one is worth less
each time. Every tier raises your top speed. When the combo ends, it is banked as
XP.

## Gear

Three slots, changed with `Tab`. Left-arm and back gear have to come off for time
trials, and the server checks; gloves may stay on. *Sandbox Unlock All* on that screen opens
everything for trying out and does not touch your real progress.

| Right arm | Level | |
|---|---|---|
| Street Wraps | 1 | The baseline |
| Carbon Grips | 3 | +10% climb and wallrun |
| Kinetic Gloves | 7 | +20% climb, wallrun and slide |
| Apex Tech Gloves | 12 | +30% climb, wallrun and slide |
| Vanguard Master Gloves | 20 | +40% climb, wallrun and slide |

| Left arm (`E`) | Level | |
|---|---|---|
| Gearless | 1 | +20% flow and XP |
| Winch Grappler | 4 | Pulls you to anything within 42 m. `Space` early to dash (9.8 to 22.2 m/s), late to go high |
| Mag Rail | 5 | Tap at a wall to bounce off it, then `Space` at once to **mag dash** (11.0 to 19.0 m/s). Out of a climb boost it goes high, out of a static jump it goes far. Hold on a left wall to hang. Rides cables uphill |
| Clamp Gauntlet | 8 | Climb while falling, cling to walls, slide down slowly |

| Back and legs (`Q`) | Level | |
|---|---|---|
| Shock Boots | 3 | Land from higher; tap in the air to slam down at full speed |
| Aero Glider | 6 | Four metres forward per metre down. After a mag bounce it opens even at deadly speed |
| Overdrive Belt | 9 | Four seconds of extra sprint and jump |

## XP, levels and stash bags

- **XP** comes from banked combos of three moves or more, from finishing time
  trials (double for a personal best) and from stash bags. Your level shows next
  to your name to everyone.
- **Stash bags** glow on roofs, tower tops, crane ends and up the Spire: 50
  common, 24 rare and 5 epic in the default city. The HUD points at the nearest
  within 60 m. They unlock ten colourways for gloves and arm gear.
- Runs by the built-in runner or with changed tuning earn nothing.

## The city

Orange, red, cyan and yellow always mean "you can use this": painted roof edges
mark crossings, rails can be vaulted, glowing discs launch you, yellow cables
are ziplines.

- **Starter Plaza** (south): close, forgiving mid-rise roofs.
- **Downtown** (north-east): towers, setbacks, climbing shafts, and the Wallrun
  Alley hanging over an avenue.
- **Industrial** (north-west): ducts, cranes to run along, cables.
- **The Spire** (centre): 226 m to the crown.

Each district has a time trial. Run through a teal ring to start; your best run
comes back as a ghost, and a fall costs time but not the run.

## Graphics

Four presets under *Settings, Graphics*, changed live.

| | Low | Medium | High | Ultra |
|---|---|---|---|---|
| Surface textures | 512 | 1024 | 2048 | 2048 |
| Sky | painted | simulated | simulated | simulated |
| Shadows | 2 cascades, 1K | 3, 2K | 4, 2K | 4, 2K |
| Ambient occlusion, TAA | | | yes | yes, finer |
| Volumetric street haze | | | | yes |
| Cars | 60 | 160 | 280 | 420 |

Frame rates for each are in [UPGRADE_REPORT.md](UPGRADE_REPORT.md).

## Files it writes

| Where | What |
|---|---|
| `config/settings.toml` | Settings and keybinds. Safe to edit; nonsense values fall back |
| `config/profile.toml` | XP, bags and loadout |
| `cache/textures/` | Generated textures, up to about 90 MB. Safe to delete |
| `%APPDATA%\skyline-parkour` or `~/.local/share/skyline-parkour` | Best times and ghosts |

`config` and `cache` sit in the project folder. Settings from the first version
are carried over.

## How it is built

```
crates/shared   city generator, movement controller, protocol, trials, bot (no engine)
crates/server   headless UDP server
crates/client   Bevy 0.20 + Avian 0.8 game
```

- **Movement** is a pure 120 Hz state machine that only sees a small
  `CollisionWorld` trait. The game backs it with Avian shapecasts, the tests
  with a headless world, and a test checks that both give the same answers.
- **The city never lies.** Every crossing the generator adds comes with the line
  that does it, and `cargo test` drives the real controller along all of them
  (3,621) and through every time trial. Six other seeds are checked too; there
  up to 0.5% of crossings may fail, but every time trial must work.
- **Surfaces** are functions from a point on a tile to colour, roughness, metal,
  occlusion, glow and height; normal maps come from the heights. Windows are not
  painted on: a small shader follows your view into a room behind each pane.
- **Networking** sends 60 snapshots a second at about 37 bytes per player over
  plain `UdpSocket`s. Each remote player is played back through a jitter buffer.
  Players simulate themselves, so a modified client could cheat at movement; the
  server rejects impossible speeds and only accepts trial times it measured too.

```sh
cargo test --workspace
cargo clippy --workspace --all-targets
cargo build --release --workspace
```

Useful on the side:

```sh
cargo run -p shared --example drive -- course 2   # what the runner does, step by step
cargo run -p shared --example bags                # where the stash bags are
cargo run --release -p client -- --solo --bot 1 --windowed 2560x1440 --quality ultra --bench 10
```
