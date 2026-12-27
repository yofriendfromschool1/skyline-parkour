# Upgrade report

What changed in the overhaul, how it was checked, and what was not.
`backup/pre_legacy_overhaul` points at the last commit before it. The movement
rules and numbers have changed since: see [LEGACY_1TO1_REPORT.md](LEGACY_1TO1_REPORT.md).

## Frame rates at 2560x1440

GeForce RTX 5080 (driver 621.47), Ryzen 7 9800X3D, Windows 11, release build, no
VSync or cap, windowed. The built-in runner plays a course while frames are
timed for 6 s after warm-up. Average FPS, with the 1% low in brackets.

| Scene | Low | Medium | High | Ultra |
|---|---|---|---|---|
| Rooftop Sprint, day | 422 (240) | 267 (213) | 248 (197) | 181 (163) |
| Wallrun Alley, sunset | 413 (234) | 281 (213) | 254 (211) | 216 (188) |
| Crane & Cable, night | | | 250 (206) | 186 (170) |
| Spire Ascent, night | 390 (218) | 264 (214) | 246 (197) | 191 (169) |

144 FPS allows 6.9 ms per frame. The slowest single frame in any of these runs
was 6.6 ms.

Ultra first ran at 122 FPS. The volumetric haze was the cause: every step of it
also reads the shadow map. Halving the steps and using 2K instead of 4K shadow
maps brought it to about 190. In side-by-side captures, 20 steps could not be
told from 40.

Repeat one with:

```sh
cargo run --release -p client -- --solo --bot 1 --time day --windowed 2560x1440 --quality ultra --bench 6
```

## Checks

| Check | Result |
|---|---|
| `cargo test --workspace` | 143 pass, 0 fail |
| `cargo clippy --workspace --all-targets` | 0 warnings |
| `cargo build --release --workspace` | 0 warnings |
| Advertised crossings driven by the real controller, default city | 3,621 of 3,621 |
| Rooftops reachable from the spawn | 100% |
| The four time trials, 64 slightly different starts each | 256 of 256 finish |
| The four time trials on the game's own physics engine | all finish |
| Six other seeds | One failed crossing out of about 3,600 in five of them, none in the sixth; every trial works |
| Two clients over real UDP, with gear, level and colourway replicated | pass |

## What was added

**Movement.** Static long jump, coil, dropdown, speed vaults, quickturn, double
wallrun, clean climb boosts, and five dashes. Speeds before and after, from the
tests:

| | m/s |
|---|---|
| Wallrun dash | 11.0 to 15.6 |
| Coil dash | 16.4 to 21.5 |
| Drop dash | 13.4 to 22.3 |
| Springboard dash | 9.8 to 18.3 |
| Dropdown chain, dash then slide | 18.9, then 23.6 |
| Mag dash | 11.0 to 19.0 |
| Grapple dash | 9.8 to 22.2 |

**Gear.** Five glove tiers, Mag Rail, Winch Grappler, Clamp Gauntlet, Aero
Glider, Overdrive Belt and Shock Boots, each with a first-person model, a model
on other players, and tests.

**Settings.** Every key can be rebound, with two inputs per action, saved as
readable TOML. Damaged files fall back instead of failing.

**Graphics.** Sixteen generated surfaces with normal, roughness, metal and
occlusion maps, cached on disk; rooms with parallax behind the windows; a
simulated sky; ambient occlusion; volumetric street haze; billboards for eight
invented brands; penthouses, skylights, cooling towers and turning fans; street
lamps and moving traffic; water to the horizon.

**Progression.** XP from combos, trials and 79 stash bags; levels unlock gear,
bags unlock colourways.

## Found by looking and measuring

- Every generated texture had a faint seam where it repeats, because the noise
  did not wrap. A test caught it on brushed steel; it is now tested directly.
- The pick-up sound for stash bags would have been silent: sounds came from a
  hand-kept list. There is one list now, and a test that nothing is missing.
- Shadows were pure blue by day and purple at sunset. Light from the sky is now
  greyer than the sky, as it is in a real street.
- Roofs in moonlight shadow were black, nameplates overlapped course labels, and
  menus were hard to read over a bright scene.
- From the Spire the city ended in a hard-edged grey band; now it is an island.

## Not checked, and known limits

- **Nobody has played it by hand yet.** Movement was driven by tests and the
  built-in runner. How the mouse and the dash timing feel is for a person to
  judge. The numbers are in `Tuning` in `crates/shared/src/movement.rs` and
  can be changed live with `F1`.
- **Sound was never heard**, only checked for level, clicks and completeness.
- Multiplayer was tested on one machine, including simulated delay and loss, not
  between two real ones over the internet.
- Frame rates were measured on this one graphics card. The default preset is
  Ultra; weaker cards should start at Medium.
- Rooms are drawn only behind windows close enough to show them. Further away
  the windows are flat, which can be noticed on glass towers at mid distance.
- Players simulate their own movement, so a modified client could cheat. The
  server rejects impossible speeds and times trials itself.
