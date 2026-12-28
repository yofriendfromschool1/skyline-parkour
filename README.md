# Skyline

First-person rooftop parkour for one or many players. Run, vault, wallrun, dash
and climb across a 1.2 km city that is generated from a seed, with real UDP
multiplayer. Everything in it (city, textures, sky, characters, brands, sound) is
made by code in this repository; there are no asset files and nothing is taken
from another game.

![A crossing at night, path traced](docs/night.jpg)
![Another player on the roofs, over the network](docs/multiplayer.jpg)
![Gear & Gloves with the runner beside it](docs/loadout.jpg)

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
| `--lighting traced` | `standard`, `traced` or `pathtraced`, for this run only |
| `--upscale 67` | Draw the city at 77, 67, 59 or 50% and enlarge it with FSR 1, for this run only |
| `--latency pacing` | `off`, `on` or `pacing`, for this run only |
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
of the game (network protocol 9). The server keeps leaderboards in `skyline-leaderboard.tsv`.

## Controls

Every key can be changed under *Settings, Keybinds*: click a slot, then press a key
or a mouse button. Two inputs per action. *Reset to Legacy Defaults* brings back
this table. You always sprint; there is no key for it.

| Key | Action |
|---|---|
| `W A S D`, mouse | Run and look |
| `Space` | Up: jump, vault, pull up on a ledge, wallclimb, wallrun |
| `Shift` | Down: slide at speed, dropdown beside a roof edge, coil in the air, roll just before landing |
| `Ctrl` or `C` | Crouch and crawl; after Charge in the air, downshift |
| Middle mouse button | Charge: then `Space` for a high jump, a long jump at an edge or a static long jump off a wall behind you; then `Ctrl` in the air for a downshift |
| Left mouse button | Anchor Hook, if that is what the right arm wears |
| `G` or `J` | Switch vaults between Monkey and Speed |
| `Q` or mouse back | Quickturn |
| `E` | Left-arm gear. First of all: let go of a rope, set the far end of a cable, catch an anchor spot or a cable in reach |
| `R` | Back gear |
| `V` | Right-leg gear |
| `F` | Pulse Thrusters, if *Settings, Gameplay, Thrusters input* is on *Key* |
| `X` | Left-leg gear |
| Mouse wheel | Zoom, while looking through the Range Scope |
| `Tab` | Gear & Gloves |
| `Alt` | Walk |
| `F5` | First person, or a camera behind the runner |
| `Backspace` | Respawn at the last safe spot, or the last ring |
| `F4` | Restart the current or nearest time trial |
| `T` | Chat |
| `F1` | Tools: FPS, ping, position, live tuning, teleports |
| `F2` | Day, Sunset, Neon Night |
| `=` or numpad `+` | Debug telemetry: speed, arms, boosts, state, fall risk, frame time, latency |
| `Esc` | Menu |

Settings from an older version are carried over: keys you had changed stay put, the
rest move to this table.

## Moves

Speeds are measured by the test suite. A plain run is 10.7 m/s.

| Move | How | Worth |
|---|---|---|
| **High jump** | Charge then `Space` | 2.5 m up, against 1.5 m |
| **Long jump** | The same within a step or two of an edge | 15 m/s forward at once, even from standing |
| **Coil** | `Shift` in the air, once per jump | Lifts your feet 0.6 m over an edge |
| **Monkey vault** | Tap `Space` at anything waist high | Both hands on it and over: feet 1.95 m up, a little faster than before |
| **Monkey hop** | The same with `Space` held | Thrown off the top at 10 m/s: feet 3.75 m up from a metre-high rail |
| **Speed vault** | `G` first, then `Space` | One hand on it, no height at all, 4.2 m/s faster, and your momentum follows where you look |
| **Springboard** | Monkey: jump at something low and keep `Space` held | A high arc off the top of it. Tap Charge on the way for a dash |
| **Wall climb** | `Space` facing a wall, from the ground or while rising. No `WASD` needed | 3.4 m up. Never while falling |
| **Climb boost (WCB)** | The moment you grab on: flick up and away, tap `Space`. No `WASD` needed | Straight up: 5.2 m with the Runner Glove, 15.5 m with the best |
| **Double WCB** | Turn back to the wall, `Space`, and do it again | 10 m up one flat wall, 30 m with the best gloves |
| **Static long jump (SLJ)** | Charge then `Space` with a wall at your back in midair | Off along your keys, or with no keys 2.75 m straight up |
| **Height combo** | WCB, SLJ with no keys, WCB, wallrun, SLJ | 15 m up a bare wall with bare hands, 40 m with the best gloves |
| **Wallrun** | Jump along a wall, `Space` held | 1.35 s and 14 m, once per arm. You sink a little all the way: only the Clamp Gauntlet climbs, and only the Mag Rail stays level. *Hold to wallrun* can be switched off |
| **Double wallrun** | Turn round on the wall, or kick off and turn: `Space` again | Back along the same wall with the other arm |
| **Wall kick** | `Space` more than 0.45 s into a wallrun | Launches you where you look, always clear of the wall |
| **Ledge speed vault** | Speed mode: `Space` at the edge of a roof, off a wallrun beside it, from below, or at a run | 14.9 m/s on and 5.6 up. Into a slide it keeps everything |
| **Dropdown** | `Shift` within a metre of an edge, standing or moving | Down the wall, 25% slower, with 7.5 m of the fall forgiven |
| **Downshift** | Charge then `Ctrl` in the air | 24 m/s straight down, no forward speed lost |
| **Downslam** | Downshift out of a coil | 32 m/s down and nearly on the spot |
| **Slide** | `Shift` at speed, or held through a roll | Under pipes, faster downhill |
| **Slide jump** | `Space` in a slide | The faster the slide, the higher and further |
| **Roll** | Tap `Shift` just before landing, or hold it out of a downshift | No damage, no lost speed |

**Speed is for the air and for slides.** Legs do 10.7 m/s. Land faster and run on, and it is gone within 0.25 to 0.5 s; slide, and it stays.

**Every airtime has a budget:** one wallrun on the left arm, one on the right, and
two climb boosts. Only ground or a springboard gives them back; another wall does
not. The Mastery Glove has a third boost, the Cyber Arm a second run on each side. The ticks beside the crosshair turn red when an arm is spent.

**Nothing vaults by itself.** Run into a rail and you stop at it, as at a wall. Press
`Space` when you get there, or up to 0.15 s early, and you go over. The vault sign at the
bottom right lights up while a press would do it.

**Vaults** come in two kinds. *Monkey* is for height, *Speed* for pace: for a moment after
a speed vault your momentum follows the camera, so look where you want to go and press
`Shift` to slide or `Space` to jump. `G` switches. Under *Settings, Gameplay*, *Vault
control: By press* picks by how you press instead: hold `Space` for Monkey, tap it at speed
for Speed. Ledges at chest height and above also want `Space`.

**In the air** you steer with the keys and the mouse. `W A S D` turn you 90 degrees within
0.21 s at a run and 0.41 s at 22 m/s without costing speed, `S` stops you, and speed you
brought along stays. A key to the side with the mouse turning the same way carries you
round a corner.

**Boost timing** is counted from the moment you grab the wall and shown as
`WCB 64ms`. Up to 140 ms is crisp (green), up to 220 ms still good (amber). After
that it is a failboost (red): a small kick that uses a boost but leaves the next
climb open. Looking up at least 50 degrees gives full height. A boost only peels you 1.5 m/s off
the wall, whichever way you turned, and without keys held you stay within half a metre
of it. `A` and `D` steer along it. Nothing but the Clamp Gauntlet grabs or boosts off a
wall while you are falling.

**Downshifts** come in two kinds as well, under *Settings, Gameplay*, and neither needs
gear. *Legacy (Straight Down)* changes nothing but your fall. *New (Forward Boost)* drops
at 18 m/s and adds up to 7 m/s toward your keys or your view, can be led a little, and
multiplies your speed off a cable by 1.35 first. It runs straight on into a wallrun, a
vault or a roll. It has no downslam. *Downshift needs
boots* brings back the later rule that only Impact Boots can do it.

**Charge** (middle mouse button) is good for half a second, then takes 1.35 s to come
back. The bar at the bottom shows both: green while you can use it, amber while it
refills. A high, long or wall jump or a downshift uses it up.

**Dashes.** Press `Space` right after catching a wall, within 0.45 s, the sooner the
better. It goes where `W A S D` point, or where you look if you hold none. A wall by
itself only gives a push: what makes a dash fast is what you feed into it.

| Dash | Set-up, from a run at 10.7 m/s | Speed out |
|---|---|---|
| **Wallrun dash** | Just the wall | 14.3 m/s |
| **Charged dash** | Charged wall jump onto the next wall | 18.2 m/s |
| | Charged long jump onto the wall | 19.6 m/s |
| **Coil dash** | Coil, charged wall jump, wall | 19.5 m/s |
| **Drop dash** | Charged wall jump, fall, wall just before it is too late | 20.4 m/s |
| **Downshift dash** | New downshift onto the wall | 21.5 m/s |
| **Mag dash** | Mag bounce, then `Space` at once | 21.8 m/s |
| **Grapple dash** | Hook, then `Space` at once | 22.8 m/s |
| **Double wallrun dash** | Quickturn on the wall, dash with the other arm | 1 m/s more than the first |

Any of them into a **speed vault** (`G`, then `Space`) and a **slide** (`Shift`) keeps all
of that and adds 5 to 7 m/s, whichever way you turn. The faster you already are, the less each step
adds.

**Falling.** Up to about 4.5 m is free. Past that you need a roll, or you
stagger and get hurt; past about 18 m without one you are out and restart from
the last roof. A well-timed roll survives drops of up to about 48 m. Red mats
catch anything. Past 32 m/s you are **skydiving**: lie flat and the keys carry you across
at up to 16 m/s, look down to dive at 74. At a speed that would kill, a cable or an
anchor spot only holds if you press `Shift` just before you catch it.

**Flow.** Different moves in a row fill the meter, which raises your top speed;
repeating one is worth less each time. The longer the combo lasts, the more each move
scores: from nothing extra to +300% after fifty seconds. Every piece of gear takes its
share off those 300, shown on its card and as the part of the bar that stays empty.
Gliding does not end a combo. When it ends, it is banked as XP.

## Gear

Press `Tab`, or choose *Gear & Gloves* in the pause menu. Click anything to wear it: your
runner stands beside the panel, in the real city and light, and turns to show the arm, back
or leg you are choosing for. Type to search names, texts and numbers, or pick one slot with
the buttons beside it. *Sandbox: Unlock All Gear* opens everything for trying out and does not touch your real progress. Everything but
gloves has to come off for time trials, and the server checks.

| Right arm | Level | WCP | WRP | Flow | |
|---|---|---|---|---|---|
| Bare Hands | 1 | 12 | 80 | 0% | |
| Runner Glove | 1 | 14 | 85 | -5% | What everything is measured by |
| Obsidian Glove | 3 | 16 | 90 | -10% | |
| Mastery Glove | 7 | 18 | 94 | -15% | Three climb boosts an airtime. Hides the timing |
| Pro Custom Glove | 9 | 18 | 94 | -15% | Your accent colour |
| Habit Glove | 12 | 20 | 99 | -20% | |
| Prime Glove | 16 | 21 | 101 | -25% | |
| Twin Star Glove | 20 | 22 | 103 | -30% | Ribbon trail |
| Artisan Glove | 25 | 23 | 104 | -35% | |
| Luxe Glove | 30 | 24 | 105 | -40% | |
| Aegis Glove | 36 | 25 | 106 | -45% | |
| Radiant, Gilded, Celestial Glove | 42, 46, 50 | 26 | 107 | -50% | Ribbon trail |
| Adaptive Glove | 5 | 12 to 26 | 80 to 107 | up to -50% | Grows with your level, looks included |
| Anchor Hook | 6 | 14 | 85 | -20% | Swings from anchor spots 28 m away, 47 m with a Tether Rope, on the left mouse button |
| Cyber Arm | 18 | 16 | 90 | -40% | Two wallruns on the same side. Lean back to the wall, or press `Space` again |
| Vault Hook | 14 | 12 | 81 | -75% | Vaults turn 1.7 times your falling speed into forward speed, reach 0.8 m further, take a press half a second early, and forgive 6 m of the fall after |

WCP is wallclimb power: climb speed and height of a boost, 4.3 m at 12 and 15.5 m at 26.
WRP is wallrun power: how long a run lasts. Under the gloves sit an accent colour, a glow
and, from the Twin Star up, a light that runs through all colours.

| Left arm (`E`) | Level | Flow | |
|---|---|---|---|
| Gearless | 1 | 0% | |
| Tether Rope | 2 | -15% | Swing from the mirror balls over the streets, from up to 28 m away. The keys pump, `Shift` lets out rope, `Space` throws you off. `Shift` just before `E` stops any fall |
| Winch Grappler | 4 | -50% | A steady haul at 14 m/s in a straight line to a wall, ledge, prop or cable, 10.5 m away or up to 18.5 m at speed. Jumping out of it makes no speed but as the timed dash. Once per airtime, reloaded by ground, pads, cables, the resetter or a perfect stim pull; from the ground it is free. `Space` at once dashes, under something it throws you up. `Ctrl` reels slowly, `Shift` as it lets go leaves in a coil |
| Mag Rail | 5 | -60% | Tap at a wall to pop off it, never further than you can turn back to it. `Space` at once **mag dashes**, taking that arm's wallrun. In a hard fall press `Shift` first; past 31.5 m/s it only works straight into a wallrun (**mag fall cancel**). Ready again in 1.5 s. Hold on a left wall to hang. Pulls you along any cable at 19 m/s, uphill too. Wallruns are level and last half again as long |
| Clamp Gauntlet | 8 | -40% | Climb and boost while falling. Wallruns last half again as long and go up or down where you look; `E` on the wall switches that. `E` in the air holds on |
| Pulse Gauntlet | 10 | -50% | Punches the air and throws you 13.5 m/s faster where the chevrons point. Two charges; one comes back in midair once both are gone |
| Ice Axe | 13 | -35% | Sticks in any upright wall within 9 m, reels you in and holds you there. Three throws an airtime. `Space` leaps off, up or along your keys. *Settings, Gameplay, Tap to Ice Axe* off means holding `E` |
| Aero Redirector | 17 | -35% | Turns all your speed, falls included, to your keys or your view. Once per airtime |

| Back (`R`) | Level | Flow | |
|---|---|---|---|
| Aero Glider | 6 | -30% | Ten seconds of gliding, view always level. Keeps the speed you open it with, Charge throws it 8 m/s faster, Charge then `Ctrl` slams down out of it |
| Spring Pack | 7 | -30% | Up to three spring pads, dropped where you aim. They throw anyone 7 m up from any fall |
| Zipline Pack | 9 | -25% | `R` plants a pole within arm's reach, `R` again at the other end, up to 60 m away: three cables of your own, for everyone, both ways. Uphill they take a run-up or a Mag Rail. Face one and press `R` to take it back |
| Overdrive Stim | 10 | -50% | `R` puts it in: 30% faster at everything. `R` pulls it out: early means a wait of up to 26 s, late as little as 5, the last second almost none. Left in for 15 s it kills. With `Ctrl` held a long jump goes twice as high |
| Kinetic Resetter | 11 | -40% | In midair, once before you land: wallruns, climb boosts and all midair gear back |
| Apex Wingsuit | 14 | -45% | Dive for speed, pull up to turn it back into height. Charge fires it forward, vaults refill it, a gauge shows what is left, landings never hurt |
| Street Deck | 15 | -30% | Ride at 17 m/s, hopping small things by itself; `Space` ollies, `Ctrl` gets off. Pressed in midair, the next landing rolls the fall out forward and leaves you free to jump |
| Phase Sword | 22 | -60% | Just before the ground: the fall becomes forward speed, from up to twice the deadly height. At a wall: straight through the building with your speed, every 5 s. Held: slips through props by itself above 14 m/s |
| Uncapper Module | 26 | -100% | Switches the 75 m/s limit off, and with it the shrinking gains of jumps and dashes. Ends the combo |

| Right leg (`V`) | Level | Flow | |
|---|---|---|---|
| Range Scope | 2 | 0% | Two to fourteen times closer, with the distance. You walk while it is up |
| Pocket Radio | 2 | 0% | Four stations, all made by the game |
| Impact Boots | 3 | -20% | 9 m off every fall; `V` in midair downshifts without a roll |
| Pulse Thrusters | 12 | -35% | `Ctrl` + `Space` in midair, or a key of its own: a second jump with the best speed you had. `Shift` lets go of it |
| Phase Boots | 16 | -45% | Hold `V` to aim a hologram up to 19 m away, let go to be there. Every 4 s |

| Left leg (`X`) | Level | Flow | |
|---|---|---|---|
| Energy Can | 4 | -10% | Tap to drink: 55 health at once and no limping. Hold to throw it, then `Space` with it under your feet for one more jump |
| Cyber Leg | 24 | -50% | 15 m straight up with your speed turned to your keys, once in midair and free from the ground. Long jumps and downshifts turn with your keys, wallruns lose no speed |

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
mark crossings, rails can be vaulted, glowing discs and green pyramids launch you,
yellow cables are ziplines. Mirror balls over the streets are anchor spots for ropes and
light up when yours would reach. Red doors in the access tunnels open at a walk and fly
off at a run, and cost you nothing either way.

- **Starter Plaza** (south): close, forgiving mid-rise roofs.
- **Downtown** (north-east): towers, setbacks, climbing shafts, and the Wallrun
  Alley hanging over an avenue.
- **Industrial** (north-west): ducts, cranes to run along, cables.
- **The Spire** (centre): 226 m to the crown.

Four lanes run between the blocks. Traffic rides a green wave: it never meets at a crossing,
and the signals show why. Clouds drift over with the wind, and so do their shadows.

Each district has a time trial. Run through a teal ring to start; your best run
comes back as a ghost, and a fall costs time but not the run.

## Your runner

Look down and you see your own body; `F5` steps outside to look at all of it, gear and
colours included. Under *Settings, Visuals* the body and the arms fade separately from
solid to gone, or the first-person body can be switched off. Others always see all of
you.

## Graphics

Everything under *Settings, Graphics* changes live. Four presets:

| | Low | Medium | High | Ultra |
|---|---|---|---|---|
| Surface textures | 512 | 1024 | 2048 | 2048 |
| Sky | painted | simulated | simulated | simulated |
| Clouds, as volumes: map of the sky | 640 | 896 | 1280 | 1536 |
| Shadows | 2 cascades, 1K | 3, 2K | 4, 2K | 4, 2K |
| Ambient occlusion, TAA | | | yes | yes |
| Screen space reflections | | | 28 steps | 36 steps |
| Light shafts and street haze | | | | yes |
| Sky and skyline mirrored in glass and puddles | yes | yes | yes | yes |
| Cars | 60 | 160 | 280 | 420 |

**Lighting mode**, with any preset:

| | What it does |
|---|---|
| *Standard* | Shadow maps and a panorama of the city; on High and Ultra ambient occlusion and screen space reflections as well |
| *Ray Traced GI* | Hardware rays through the real geometry for sunlight, one bounce of light and reflections, so mirrors also show what is behind you. Needs a card with ray queries under Vulkan; without one the game stays on Standard and the menu says so |
| *Path Traced* | Light goes on bouncing until it is gone, and neon and street lamps really light the street. Eyes get used to the dark. The dearest of the three; with FSR at 67% it costs less than Ray Traced without |

**Upscaling** draws the city smaller and enlarges it with AMD FSR 1 (edge-adaptive, then
sharpened): 77, 67, 59 or 50% of the window's width and height. Menus and gauges stay native.

**Low latency mode** shortens the way from the mouse to the picture:

| | What it does |
|---|---|
| *Off* | The engine queues frames as usual |
| *On* | One frame in flight: mouse and keys are read once the card has only the newest frame left to do |
| *On + Input Pacing* | Works out when the card will come free and reads mouse and keys just in time for it. The quickest, for about 4% fewer frames |

This is the game's own code, not NVIDIA Reflex, and there is no DLSS and no frame generation;
the report says why. The telemetry (`=`)
shows frame time and the measured time from input to screen, so you can see what each
setting does. *Display sync* is Off, Fast (Mailbox) or VSync.

Frame rates for all of these are in [V4_AAA_POLISH_REPORT.md](V4_AAA_POLISH_REPORT.md), latency in
[POLISH_RT_REPORT.md](POLISH_RT_REPORT.md);
what every piece of gear is tested for is in
[LEGACY_PARITY_REPORT.md](LEGACY_PARITY_REPORT.md).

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
  painted on: a small shader follows your view into a room behind each pane, and
  works out what the pane mirrors (sky, sun, two rows of buildings) from the
  direction alone, so far towers keep their depth. The same shader lays each roof
  in one of five ways, wears down roads and pavements, and leaves puddles.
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
cargo run --release -p shared --example links     # try every crossing in the city
cargo run -p shared --example bags                # where the stash bags are
cargo run --release -p client -- --solo --bot 1 --windowed 2560x1440 --quality ultra --bench 10
```
