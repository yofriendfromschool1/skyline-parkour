# Skyline

First-person rooftop parkour for one or many players. Run, vault, wallrun, dash
and climb across a 1.8 km city of six districts that is generated from a seed, with
traffic, weather, day and night, time trials, missions, races and a school, alone or over
real UDP multiplayer. Everything in it (city, textures, sky, characters, brands, sound) is
made by code in this repository; there are no asset files and nothing is taken
from another game.

![One rooftop in every weather and at every hour](docs/weather.jpg)
![A street at night in the rain, path traced](docs/night.jpg)
![Down the open shaft of a house one can go into](docs/house.jpg)
![Two other players on the roofs, over the network](docs/multiplayer.jpg)
![Gear & Gloves, with the runner in the studio](docs/loadout.jpg)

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
| `--upscale 67` | `off`, FSR at `77`, `67`, `59` or `50`, or `dlaa`, `dlss`, `dlss-balanced`, `dlss-performance`, for this run only; `-rr` after it adds Ray Reconstruction |
| `--time sunset` | `dawn`, `day`, `sunset`, `night` or an hour from 0 to 24 |
| `--weather storm` | `clear`, `overcast`, `rain`, `storm`, `snow` or `dynamic` |
| `--latency pacing` | `off`, `on` or `pacing`, for this run only |
| `--warp off` | Frame Warp `on` or `off`, for this run only |
| `--bot 2` | Watch the built-in runner do a time trial, 1 to 15 |
| `--seed 7` | A different city (solo and host) |
| `--lag 100` | Add 100 ms each way, to try a bad connection |

`--help` lists the rest.

### NVIDIA DLSS

It is not in this repository and never will be: it is NVIDIA's, under NVIDIA's licence. On
Windows with a GeForce RTX card, fetch it once and build again:

```sh
powershell -ExecutionPolicy Bypass -File scripts/get-dlss.ps1
cargo build --release -p client
```

The script puts everything into `vendor_sdk/`, which git ignores. Using it means accepting
`vendor_sdk/dlss/LICENSE.txt`. NVIDIA's library may ask NVIDIA's servers for a newer model
when the game starts. Without it the game builds and runs just the same, and the menu
says that DLSS is not there.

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
of the game (network protocol 13). The server keeps leaderboards in `skyline-leaderboard.tsv`,
one without gear and one with for every trial. Cars, clouds, rain and lightning are the same for
all, at the same moment, and so is every door: opened, shut or in pieces.

## Controls

Every key can be changed under *Settings, Keybinds*: click a slot, then press a key
or a mouse button. Two inputs per action. *Reset to Legacy Defaults* brings back
this table. You always sprint; there is no key for it.

| Key | Action |
|---|---|
| `W A S D`, mouse | Run and look |
| `Space` | Up: jump, vault, pull up on a ledge, wallclimb, wallrun |
| `Shift` | Down: slide at speed, dropdown beside a roof edge (held: hang on to the wall), coil in the air, roll just before landing |
| `Ctrl` | Crouch and crawl, which heals faster; in the air, dive; after Charge in the air, downshift |
| Middle mouse button | Charge: then `Space` for a high jump, a long jump at an edge or a static long jump off a wall behind you; then `Ctrl` in the air for a downshift |
| Left mouse button | Anchor Hook, if that is what the right arm wears |
| `G` or `J` | Switch vaults between Monkey and Speed |
| `Q` or mouse back | Quickturn |
| `E` | Left-arm gear. First of all: let go of a rope, set the far end of a cable, catch an anchor spot or a cable in reach |
| `R` | Back gear |
| `V` | Right-leg gear |
| `F` | Interact: open or shut the door you look at |
| `C` | Pulse Thrusters, if *Settings, Gameplay, Thrusters input* is on *Key* |
| `X` | Left-leg gear |
| Mouse wheel | Zoom, while looking through the Range Scope |
| `Tab` | Gear & Gloves |
| `Alt` | Walk |
| `F5` | First person, or a camera behind the runner |
| `Backspace` | Respawn at the last safe spot, or the last ring |
| `B` | Time trials: the board, medals, best times |
| `M` | Missions |
| `N` | Races; in the lobby of one, ready to start |
| `F4` | Restart the trial, mission, race or lesson, or go to the nearest trial |
| `T` | Chat |
| `F1` | Tools: FPS, ping, position, live tuning, teleports |
| `F2` | Dawn, Day, Sunset, Night |
| `F3` | Weather |
| `F10` or `H` | Hide everything on the screen but the city |
| `=` or numpad `+` | Debug telemetry: speed, arms, boosts, state, fall risk, frame time, latency |
| `Esc` | Menu |

Settings from an older version are carried over: keys you had changed stay put, the
rest move to this table. `F` used to be the Thrusters and `C` a second Crouch.

## Moves

Speeds are measured by the test suite. A plain run is 10.7 m/s.

| Move | How | Worth |
|---|---|---|
| **High jump** | Charge then `Space` | 2.5 m up, against 1.5 m |
| **Long jump** | The same within a step or two of an edge | 15 m/s forward at once, even from standing |
| **Coil** | `Shift` in the air, once per jump | Lifts your feet 0.6 m over an edge |
| **Monkey vault** | Tap `Space` at anything waist high | Both hands on it and over: feet 1.95 m up, a little faster than before |
| **Monkey hop** | The same with `Space` held | Thrown off the top at 10 m/s: feet 3.75 m up from a metre-high rail |
| **Speed vault** | `G` first, then `Space` | One hand on it, no height and no speed lost or made, and your momentum follows where you look |
| **Edge jump** | `Space` within a step of the edge of a roof, or just past it | 1.75 times your speed, up to 18.7 m/s |
| **Springboard** | Monkey: jump at something low and keep `Space` held | A high arc off the top of it. Tap Charge on the way for a dash |
| **Wall climb** | `Space` facing a wall, from the ground or while rising. No `WASD` needed | 3.4 m up. Never while falling |
| **Climb boost (WCB)** | The moment you grab on: flick up and away, tap `Space`. No `WASD` needed | Straight up: 5.2 m with the Runner Glove, 15.5 m with the best |
| **Double WCB** | Turn back to the wall, `Space`, and do it again | 10 m up one flat wall, 30 m with the best gloves |
| **Static long jump (SLJ)** | Charge then `Space` with a wall at your back in midair | Off along your keys, or with no keys 2.75 m straight up. As often in one airtime as Charge comes back |
| **Bounce chain** | Mag Rail: `E` at a wall, then Charge and `Space` within 0.35 s, and again when both are back | Climbs any facade for as long as you keep it up |
| **Height combo** | WCB, SLJ with no keys, WCB, wallrun, SLJ | 15 m up a bare wall with bare hands, 40 m with the best gloves |
| **Wallrun** | Jump along a wall, `Space` held | 1.35 s and 14 m, once per arm. You sink a little all the way: only the Clamp Gauntlet climbs, and only the Mag Rail stays level. *Hold to wallrun* can be switched off |
| **Double wallrun** | Turn round on the wall, or kick off and turn: `Space` again | Back along the same wall with the other arm |
| **Wall kick** | `Space` more than 0.45 s into a wallrun | Launches you where you look, always clear of the wall |
| **Ledge speed vault** | Speed mode: `Space` at the edge of a roof, off a wallrun beside it, from below, or at a run. From 0.18 s early to 0.16 s after you hit the wall | 14.9 m/s on and 5.6 up. At dash speed flat over the edge, and into a slide it keeps everything |
| **Dropdown** | `Shift` within a metre of an edge, standing or moving | Down the wall, 25% slower, with 7.5 m of the fall forgiven. Held, your arms hold on for 2.2 s, 3.3 s with the Mag Rail or the Clamp Gauntlet; a gauge shows what is left |
| **Dive** | `Ctrl` in the air, at any speed, for as long as you hold it | Head first and down. Keeps your forward speed and can be steered; the slower you are, the steeper. It lands as hard as the height it came from, and goes over into a wallrun or a roll |
| **Downshift** | Charge then `Ctrl` in the air | 24 m/s straight down, no forward speed lost |
| **Downslam** | Downshift out of a coil | 32 m/s down and nearly on the spot. *Settings, Gameplay, Allow Downslam* off makes it a plain downshift |
| **Slide** | `Shift` at speed, or held through a roll | Under pipes, faster downhill |
| **Slide jump** | `Space` in a slide | The faster the slide, the higher and further |
| **Roll** | Tap `Shift` just before landing, or hold it out of a downshift | No damage, no lost speed |

**Speed is for the air and for slides.** Legs do 10.7 m/s. Land faster and run on, and it is gone within 0.25 to 0.5 s; slide, and it stays.

**Every airtime has a budget:** one wallrun on the left arm, one on the right, and
two climb boosts. Only ground or a springboard gives them back; another wall does
not. The Mastery Glove has a third boost, the Cyber Arm a second run on each side. The ticks beside the crosshair turn red when an arm is spent.

**Nothing vaults by itself.** Run into a rail and you stop at it, as at a wall. Press
`Space` when you get there, or up to 0.12 s early, and you go over. The vault sign at the
bottom right lights up while a press would do it.

**Vaults** come in two kinds. *Monkey* is for height, *Speed* for pace: for a moment after
a speed vault your momentum follows the camera, so look where you want to go and press
`Shift` to slide or `Space` to jump. `G` switches. Under *Settings, Gameplay*, *Vault
control: By press* picks by how you press instead: hold `Space` for Monkey, tap it at speed
for Speed. Ledges at chest height and above also want `Space`.

**In the air** you steer with the keys and the mouse. `W A S D` turn you 90 degrees within
0.21 s at a run and 0.41 s at 22 m/s without costing speed, `S` stops you, and speed you
brought along stays. A key to the side with the mouse turning the same way carries you
round a corner. The opposite key turns you round at once, on the ground and in the air: no
skid, no crawl through zero. Only a slide and speed no legs could run brake first.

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
of that and adds about 1.5 m/s from the slide, whichever way you turn. The faster you already are, the
less each step adds.

**Speed fades in open air.** For half a second after a push nothing is lost, so a dash over a
gap stays crisp. After that everything above a run bleeds away: 20 m/s is about 14 after three and
a half seconds. The Uncapper Module takes no part in it.

**On the flat, speed becomes height.** A jump at a run is 1.5 m high, one at 40 m/s up to 4 m,
and with the uncapper over 7. Half of what was above a run is gone after it.

**Slides run on your legs.** A full slide is 1.5 s with the Runner Glove, less with bare hands,
up to 2.3 s and more with the best, half as long again with the Mag Rail or the Clamp Gauntlet.
Then you are back on your feet and braking. It comes back in 2.2 s of not sliding; a grapple in
a slide fills it at once.

**Falling.** Up to 13 m is free. From there on it hurts, more with every metre, and from 31.5 m it
kills. A bar shows how close you are to that while you fall. A **roll** is worth what its timing is
worth, and tells you to the millisecond: `Shift` within 110 ms before the ground is *crisp* and
costs nothing, neither health nor pace, up to 380 ms is *early* and costs more the earlier and the
further, up to 100 ms after it is *late* and saves about half. Past 31.5 m even a crisp one hurts, and
past 50 m none helps. Red mats catch anything.

**Hurt legs are slow:** three quarters of the pace at half health, little over half near the end.
They begin to heal after 3 s. Duck down (`Ctrl` on the ground) and it begins after 0.75 s and goes
2.75 times as fast; an Energy Can or the Overdrive Stim does it at once. A car
that is moving kills.

Past 32 m/s you are **skydiving**: lie flat and the keys carry you across at up to 16 m/s, look down
to dive at 74. A cable takes a fall no better than the ground does: it hurts or kills just the same,
unless you press `Shift` within 0.35 s before you catch it, and then it costs nothing from any height. An
anchor spot wants the same press. The Winch Grappler ends any fall if you aim it a little down along
a wall and press `Space` as you reach it, in a moment a fifth of a second wide; early, late, level or
into the ground it does not. Pulse Thrusters and Phase Boots begin a new fall where you use them.

**Indoors.** Forty houses, some in every district, can be gone into: lobbies, offices, stores, arcades,
parking decks and long corridors to wallrun, 274 floors in all. Each has stairs and an open shaft to climb by
wall jumps, and glass bridges join eleven pairs of them. `F` opens or shuts the door you look at; run or dash
into one and it flies open or breaks. The large windows high up break as well, for whoever comes at them at a
run. Broken things are whole again after 14 seconds. *Settings, Gameplay, Disable Props* clears everything off
roofs and streets that only stands about; routes, cables, pads and mats stay.

**Flow.** Different moves in a row fill the meter, which raises your top speed;
repeating one is worth less each time. The longer the combo lasts, the more each move
scores: from nothing extra to +300% after fifty seconds. Every piece of gear takes its
share off those 300, shown on its card and as the part of the bar that stays empty.
Gliding does not end a combo. When it ends, it is banked as XP.

## Gear

Press `Tab`, or choose *Gear & Gloves* in the pause menu. Click anything to wear it: your
runner stands beside the panel in a studio of their own, and holds out the arm or turns the leg or
back you are choosing for. The card below compares it with what you wear. Type to search names, texts and numbers, or pick one slot with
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
| Winch Grappler | 4 | -50% | One tap: a steady haul at 14 m/s in a straight line to a wall, ledge, prop or cable, 14.5 m away or up to 24 m at speed. Tap again to let go. Jumping out of it makes no speed but as the timed dash. Once per airtime, reloaded by ground, pads, cables, the resetter or a perfect stim pull; from the ground it is free. `Space` at once dashes, under something it throws you up. `Ctrl` reels slowly, `Shift` as it lets go leaves in a coil. Out of a deadly fall it takes the wall and the timing described under *Falling* |
| Mag Rail | 5 | -60% | Tap at a wall to pop off it, never further than you can turn back to it. `Space` at once **mag dashes**, taking that arm's wallrun. In a hard fall press `Shift` first; past 31.5 m/s it only works straight into a wallrun (**mag fall cancel**). Ready again in 1.5 s. Hold on a left wall to hang. Pulls you along any cable at 19 m/s, uphill too. Wallruns are level and last half again as long |
| Clamp Gauntlet | 8 | -40% | Climb and boost while falling. Wallruns last half again as long and go up or down where you look; `E` on the wall switches that. `E` in the air holds on |
| Pulse Gauntlet | 10 | -50% | Punches the air and throws you 13.5 m/s faster where the chevrons point. Two charges; one comes back in midair once both are gone |
| Ice Axe | 13 | -35% | Sticks in any upright wall within 9 m, reels you in and holds you there. Three throws an airtime. `Space` leaps off, up or along your keys. *Settings, Gameplay, Tap to Ice Axe* off means holding `E` |
| Aero Redirector | 17 | -35% | Turns all your speed, falls included, to your keys or your view. Once per airtime |

| Back (`R`) | Level | Flow | |
|---|---|---|---|
| Aero Glider | 6 | -30% | Ten seconds of gliding, view always level. Keeps the speed you open it with, Charge throws it 8 m/s faster, dead level, never up, Charge then `Ctrl` slams down out of it |
| Spring Pack | 7 | -30% | Up to three spring pads, dropped where you aim. They throw anyone 7 m up from any fall |
| Zipline Pack | 9 | -25% | `R` plants a pole within arm's reach, `R` again at the other end, up to 60 m away: three cables of your own, for everyone, both ways. Uphill they take a run-up or a Mag Rail. Face one and press `R` to take it back |
| Overdrive Stim | 10 | -50% | `R` puts it in: 30% faster at everything. `R` pulls it out: early means a wait of up to 26 s, late as little as 5, the last second almost none. Left in for 15 s it kills. With `Ctrl` held a long jump goes twice as high |
| Kinetic Resetter | 11 | -40% | In midair, once before you land: wallruns, climb boosts and all midair gear back |
| Apex Wingsuit | 14 | -45% | Dive for speed, pull up to turn it back into height. Charge fires it forward, vaults refill it, a gauge shows what is left, any fall drains it, faster the steeper. The horizon stays level. A landing is as hard as you come in: pull up first, or roll |
| Street Deck | 15 | -30% | Ride at 17 m/s, hopping small things by itself; `Space` ollies, `Ctrl` gets off. Pressed in midair, the next landing rolls the fall out forward and leaves you free to jump |
| Phase Sword | 22 | -60% | Just before the ground: the fall becomes forward speed, from up to twice the deadly height. At a wall: straight through the building with your speed, every 5 s. Held: slips through props by itself above 14 m/s |
| Uncapper Module | 26 | -100% | Switches the 75 m/s limit off, and with it the shrinking gains of jumps and dashes. Ends the combo |

| Right leg (`V`) | Level | Flow | |
|---|---|---|---|
| Range Scope | 2 | 0% | Two to fourteen times closer, with the distance. You walk while it is up |
| Pocket Radio | 2 | 0% | Four stations, all made by the game |
| Impact Boots | 3 | -20% | 9 m off every fall; `V` in midair downshifts without a roll |
| Pulse Thrusters | 12 | -35% | `Ctrl` + `Space` in midair, or a key of its own: a second jump with the best speed you had, and whatever you had fallen is forgotten. `Shift` lets go of it |
| Phase Boots | 16 | -45% | Hold `V` to aim a hologram up to 19 m away, let go to be there, without the fall you were in. Every 4 s |

| Left leg (`X`) | Level | Flow | |
|---|---|---|---|
| Energy Can | 4 | -10% | Tap to drink: all your health at once, and quick legs again. Hold to throw it, then `Space` with it under your feet for one more jump |
| Cyber Leg | 24 | -50% | 15 m straight up with your speed turned to your keys, once in midair and free from the ground. Long jumps and downshifts turn with your keys, wallruns lose no speed |

## XP, levels and stash bags

- **XP** comes from banked combos of three moves or more, from finishing time
  trials (double for a personal best) and from stash bags. Your level shows next
  to your name to everyone.
- **Stash bags** glow on roofs, tower tops, crane ends and up the Spire: 90
  common, 40 rare and 5 epic in the default city. The HUD points at the nearest
  within 60 m. They unlock ten colourways for gloves and arm gear.
- **Four more colourways** come from playing: *Podium* for 5 gold medals, *Master Class* for 15,
  *Courier Line* for 8 missions, *Graduate* for the whole school.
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
- **Industrial** (west), with the **Waterfront** at its edge: ducts, cables, stacks of
  containers, ships, and harbour cranes with arms to run along.
- **Neon Midtown** (east): billboards, bright bridges, signs in every colour.
- **The Megatower Site** (north): bare floors, girders, scaffolds, and a crane at the top of it all.
- **The Spire** (centre): 226 m to the crown.

Signs over the streets say where one district ends and the next begins.

**Traffic** is real: 2,400 cars, vans and buses on every street, stopping at the signals, the same
for everyone. Get in front of a moving one and the run is over. One that stands is just something to
vault, pavements are safe, and roofs of cars can be landed on and ridden.

**Weather and hours.** Clear, overcast, rain, thunderstorms and snow, or one after another as it
comes. Rain wets roofs and roads and fills puddles, lightning lights the city before the thunder
arrives, snow settles. The sun rises, crosses and sets, or stands where you put it. None of it
changes how the controls feel.

## Things to do

| | | |
|---|---|---|
| `B` | **Time trials** | Fifteen, from *Beginner Rooftop Sprint* (36 s for the built-in runner) to *Skyline Marathon* (five minutes). Each has two boards, without gear and with. Three are made for one piece of gear, which you are lent |
| `M` | **Missions** | Fifteen: couriers, climbs, combos to hold, and runs without gear or without a scratch, against the clock |
| `N` | **Races** | Six, against everybody on the server who joins, or against three runners of the house when alone. All start at the same moment |
| Menu | **Tutorials** | Eighteen short lessons in three stages, in a school of their own over the avenues, with *your* keys on the signs. Gear for a lesson is lent |

Medals go by the time of the built-in runner on the same course: bronze 1.8 times it, silver 1.35,
gold 1.08, master 0.9. Your own best comes back as a ghost, and so does a pacer for gold or master,
under *Settings, Gameplay*. Splits show how you stand at every ring. A fall costs time but not the
run; `F4` starts it again. Run through a teal ring to start one without the board.

## Your runner

A hoodie with a sewn hood, joggers, trainers, a gaiter and shades, and a sling bag: one skin over real
bones, with cloth that creases where joints bend and hands that close round what they hold. Look down and you see your own body; `F5` steps outside to look at all of it, gear and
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
| Shadows (in the ray traced modes only for haze, and smaller) | 2 cascades, 1K | 3, 2K | 4, 2K | 4, 2K |
| Ambient occlusion, TAA | | | yes | yes |
| Screen space reflections | | | 28 steps | 36 steps |
| Light shafts and street haze | | | | 6 steps |
| Sky and skyline mirrored in glass and puddles | yes | yes | yes | yes |
| Cars drawn near you | 60 | 160 | 280 | 420 |
| Small things drawn up to | 190 m | 290 m | 370 m | 460 m |

**Lighting mode**, with any preset:

| | What it does |
|---|---|
| *Standard* | Shadow maps and a panorama of the city; on High and Ultra ambient occlusion and screen space reflections as well |
| *Ray Traced GI* | Hardware rays through the real geometry for sunlight, one bounce of light and reflections, so mirrors also show what is behind you. Needs a card with ray queries under Vulkan; without one the game stays on Standard and the menu says so |
| *Path Traced* | Light goes on bouncing until it is gone, and neon and street lamps really light the street. Eyes get used to the dark. The dearest of the three; with FSR at 67% it costs less than Ray Traced without |

**Upscaling** draws the city smaller and makes it large again. Menus and gauges stay native. *Native*
is every pixel the window has.

| | What it does |
|---|---|
| *AMD FSR 1* | Edge-adaptive, then sharpened, from one frame. Any card. 77, 67, 59 or 50% of width and height |
| *NVIDIA DLSS* | A network on a GeForce RTX card builds each frame from several smaller ones. From DLAA (native size) to Performance. Only in builds with NVIDIA's SDK, see above |
| *Ray Reconstruction* | With DLSS and one of the ray traced modes: NVIDIA's network cleans the noise of the rays instead of the game's own filters. Better reflections, at a price |

**Low latency mode** shortens the way from the mouse to the picture:

| | What it does |
|---|---|
| *Off* | The engine queues frames as usual |
| *On* | One frame in flight: mouse and keys are read once the card has only the newest frame left to do |
| *On + Input Pacing* | Works out when the card will come free and reads mouse and keys just in time for it. The quickest, for about 4% fewer frames |

**Frame Warp** (*Native GPU*) turns the finished picture to where the mouse is at that very moment. A
thread of its own reads the mouse, the card looks at the sum when everything is drawn, and hands and
display stay where they belong. The city is drawn from the start as it will be seen then, so hardly
anything is left to make up at the edges. From mouse to finished picture that is 0.3 ms instead of 11
to 16 ms; keys take as long as before. It costs about 2 to 4% of the frames. It works on any card with
Vulkan that lets the computer write where the card reads, and falls back to the newest number at
hand-over where it does not.

All of this is the game's own code, not NVIDIA Reflex or Reflex 2, and there is no frame generation.
The telemetry (`=`) and *Show FPS & Delay* show frame time and the measured times for mouse and keys, so
you can see what each setting does. *Display sync* is Off, Fast (Mailbox) or VSync.

Frame rates and latency for all of these, and why NVIDIA's own Reflex 2 is not in it, are in
[V6_POLISH_REPORT.md](V6_POLISH_REPORT.md); what is and is not possible with DLSS 5 is in
[V5_REPORT.md](V5_REPORT.md);
what every piece of gear is tested for is in
[LEGACY_PARITY_REPORT.md](LEGACY_PARITY_REPORT.md).

## Files it writes

| Where | What |
|---|---|
| `config/settings.toml` | Settings and keybinds. Safe to edit; nonsense values fall back |
| `config/profile.toml` | XP, bags and loadout |
| `cache/textures/` | Generated textures, up to about 90 MB. Safe to delete |
| `%APPDATA%\skyline-parkour` or `~/.local/share/skyline-parkour` | Best times and ghosts, for each division |

`config` and `cache` sit in the project folder. Settings from the first version
are carried over.

## How it is built

```
crates/shared   city generator, movement controller, protocol, trials, bot (no engine)
crates/server   headless UDP server
crates/client   Bevy 0.20 game
```

- **Movement** is a pure 120 Hz state machine that only sees a small
  `CollisionWorld` trait. Game, server and tests all use the same small one, made of boxes in a
  grid, so what a test proves is what the game does.
- **The city never lies.** Every crossing the generator adds comes with the line
  that does it, and `cargo test` drives the real controller along all of them
  (7,910) and through every time trial, race, mission and lesson. Six other seeds are checked too; there
  up to 0.5% of crossings may fail, but every time trial must work. And any number at all has to
  make a complete city.
- **One clock for the world.** Cars, clouds, rain and lightning are worked out from the seed and
  the time, so a server only has to say what time it is, and everybody sees the same car in the
  same place.
- **What is far is drawn cheaply.** The city is kept in squares of 100 m, each in a plain form that
  is always there and a fine one, built in the background when somebody comes near. Shadows and rays
  have simpler shapes of their own, and a car wears one of four, from 28,000 triangles down to 900.
- **A display at rest does nothing.** A test stands on a roof and counts: no text, colour or layout is
  touched in a second.
- **Surfaces** are functions from a point on a tile to colour, roughness, metal,
  occlusion, glow and height; normal maps come from the heights. Windows are not
  painted on: a small shader follows your view into a room behind each pane, and
  works out what the pane mirrors (sky, sun, two rows of buildings) from the
  direction alone, so far towers keep their depth. The same shader lays each roof
  in one of five ways, wears down roads and pavements, furnishes 26,000 shops on the ground floors,
  and leaves puddles.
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
