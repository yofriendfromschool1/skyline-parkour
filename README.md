# Skyline

First-person rooftop parkour for one or many players. Run, vault, wallrun and
climb across a 1.2 km city that is generated from a seed, with real UDP
multiplayer. Everything in it (city, textures, sky, characters, sound) is made
by code in this repository; there are no asset files.

![Two players in Downtown Wallrun Alley](docs/multiplayer.jpg)
![Neon Night](docs/night.jpg)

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

Everyone gets the host's city automatically. The server keeps leaderboards in
`skyline-leaderboard.tsv`.

## Controls

| Key | Action |
|---|---|
| `W A S D`, mouse | Run and look (sprinting is automatic) |
| `Space` | Jump; hold at a wall to climb or wallrun |
| `Ctrl` or `C` | Slide; tap just before landing to roll |
| `Ctrl` + `Space` | Long jump |
| `Shift` | Walk |
| `1` `2` `3` | Gear: none, Swing Hook, Mag-Glove |
| `E` or right mouse | Hold to swing (with the hook) |
| `R` | Respawn at the last safe spot, or the last ring |
| `Backspace` | Restart the current or nearest time trial |
| `T` or `Enter` | Chat |
| `F1` | Tools: FPS, ping, position, live tuning, teleports |
| `F2` | Day, Sunset, Neon Night |
| `Esc` | Menu |

With the tools open: `F5`-`F8` jump to a district, `F9` shows the built-in
runner on the nearest course, `[` `]` pick a tuning value and `-` `=` change it.
Times set by the runner or with changed tuning are not saved.

## Moves

| Move | How | Worth |
|---|---|---|
| **Long jump** | `Ctrl` + `Space` while running | About 10 m, against 7 m for a normal jump |
| **Vault** | Run into anything waist high | Keeps your speed |
| **Dash vault** | Vault and press `Space` | A burst of speed and some height |
| **Wall climb** | Hold `Space` facing a wall | About 4.5 m up, once per wall |
| **Climb boost (WCB)** | While climbing, turn away and press `Space` | Another 2.4 m up and well out |
| **Double WCB** | Boost into the opposite wall, climb, repeat | Up a whole shaft on one stamina bar |
| **Wallrun** | Jump along a wall, `Space` held | About 17 m |
| **Wall kick** | `Space` during a wallrun | Launches you where you look |
| **Slide** | `Ctrl` at speed | Under pipes, faster downhill |
| **Roll** | Tap `Ctrl` just before landing | No damage, no lost speed |

**Falling.** Up to about 4.5 m is free. Past that you need a roll, or you
stagger and get hurt; past about 18 m without one you are out and restart from
the last roof. A well-timed roll survives drops of up to about 48 m. Blue mats
catch anything.

**Flow.** Different moves in a row fill the meter; repeating one is worth less
each time. Every tier raises your top speed. Standing still drains it.

**Combos to try**

- `Vault → Long jump → Roll`: the bread and butter of the Starter Plaza.
- `Long jump → Wallrun → Wall kick → Wallrun`: any two facing towers.
- `Wall climb → WCB → Double WCB → Ledge`: the shafts with coloured stripes.
- `Springboard → Zipline → Long jump`: hop off a cable with `Space` to keep all
  of its speed.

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
comes back as a ghost, and a fall costs time but not the run. Gear has to be put
away.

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
  (about 3,600) and through every time trial. Six other seeds are checked too;
  there up to 0.5% of crossings may fail, but every time trial must work.
- **Networking** sends 60 snapshots a second at about 33 bytes per player over
  plain `UdpSocket`s. Each remote player is played back through a jitter buffer.
  Players simulate themselves, so a modified client could cheat at movement; the
  server rejects impossible speeds and only accepts trial times it measured too.

```sh
cargo test --workspace
cargo clippy --workspace --all-targets
cargo build --release --workspace
```

To see what the runner does on any crossing or course:
`cargo run -p shared --example drive -- course 2`.

Settings, best times and ghosts are kept in `%APPDATA%\skyline-parkour` on
Windows and `~/.local/share/skyline-parkour` elsewhere.
