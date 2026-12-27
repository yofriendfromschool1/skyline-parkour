# Keybinds, vaults, boosts, dashes, downshifts and the gear menu

Many numbers here have since changed: see [OVERHAUL_V2_REPORT.md](OVERHAUL_V2_REPORT.md).

What was wrong, what it does now, and what has not been checked. "Before" is the
branch `backup/pre_keybinds_vault_dash_fix`. Speeds and heights come from the test
suite, at 0.3 m per stud.

## What changed

| | Before | Now |
|---|---|---|
| Keys | Charge also rolled and sprinted; Crouch also slid, coiled and dropped down | Down, Crouch and Charge each do their own job, on the requested mapping |
| Sprint | Held, cost stamina | Always on at 10.7 m/s, the old sprint speed. Stamina is gone |
| Gear menu | Opened, but refused every locked item without a word, and nothing mentioned it | *Gear & Gloves* on the HUD and in the pause menu, a sandbox switch across the top, a reason on every locked item, hands visible while they change |
| Vaults | One kind, with a small pop | Monkey: a tap skips over, held hops at 9.6 m/s. Speed: no pop, +2.4 m/s, momentum turns to the view for 0.45 s. `G` switches, or *Auto* |
| Climb boost | Needed `W`; pushed 6.4 to 8.4 m/s the way you turned | No keys needed; 3 m/s off the wall whichever way you turn |
| Crisp boost height | 4.9 m bare, 8.7 m Vanguard | 5.8 m and 10.4 m |
| Two boosts off one flat wall | Flew off it after the first | 11.2 m bare, 20.3 m Vanguard, no sideways drift, no keys |
| Wallrun dash | +4.6 m/s, only when turned off the wall | x1.85 at 15 ms, x1.65 at 180 ms, along `WASD` or the view |
| Downshift, Legacy | 23 m/s | 24 m/s straight down; downslam 32 m/s, keeps 30% of speed |
| Downshift, New | Shock Boots only, no forward speed | Gearless, 18 m/s down and up to 7 m/s forward |

### Dash chains

| | Before | Now | Then speed vault and slide |
|---|---|---|---|
| Wallrun dash | 12.0 to 16.6 | 12.0 to 21.6 m/s | 23.8 |
| Double wallrun dash | same as above | 12.0 to 22.7 | 24.7 |
| Coil dash | 16.0 to 21.1 | 12.2 to 24.2 | 27.2 |
| Drop dash | 14.9 to 21.8 | 12.2 to 25.6 | |
| Mag dash | 11.0 to 19.0 | 11.0 to 19.2 | 23.8 |
| Grapple dash | 9.8 to 22.2 | 10.7 to 24.0 | 27.3 |
| Dropdown, wall jump, double wallrun, dash | up to 21.2 in all | 20.5 | 24.7 |

Two dashes in a row go 10.7, 19.2, 29.3 m/s. Above 14 m/s each one adds a little less,
and none goes past 45 m/s.

## Settings

`config/settings.toml` moves from version 2 to 3 when the game next saves it. Keys
that had been changed stay where they are, the rest take the new defaults, and no
action is left without a key. New under `[gameplay]`: `vault_control = "toggle"` or
`"auto"`, and `downshift_requires_boots = false`.

## Checks

- `cargo test --workspace`: 230 pass. Clippy and the release build: no warnings.
- Menus are tested by clicking. A headless copy of the real interface (layout, text,
  mouse picking) binds a key and a mouse button to all 40 slots, resets them, opens
  Gear & Gloves with `Tab`, equips every item, and checks that the controller and the
  hands follow. It runs at 720p, 900p and 3440 x 1440.
- All 3,621 crossings of the default city, and all four time trials 64 times each. In
  six other cities 6 crossings fail in total, as before, and every trial works.
- A second client sees dropdown, boost, downshift, dash and speed vault over the
  network, at full speed.
- Ultra at 1440p on Rooftop Sprint: 176 FPS on average, slowest frame 7.3 ms.
- Pictures in `build/qa_shots/`: `menu_keybinds`, `loadout_menu`, `menu_gameplay`,
  `menu_pause`, `hud_vault`, `hud_speed_vault`, `move_dash`.

## Worth knowing

- **Early kicks are dashes now.** `Space` within 0.45 s of catching a wall goes flat and
  fast. For height, wait longer, or use a wall jump.
- **`Shift` on open ground at walking pace does nothing.** Crouching is `Ctrl`.
- **Vaults still start by themselves** when you run into something. The mode only
  decides what kind.
- **Kicking off obstacles in midair (springboards) is Monkey only.** Launch pads work
  in both.
- **A boost looking level is only 2.9 m high.** It used to throw you outward instead.
- The built-in runner lets go of `Space` sooner in climbing shafts and kicks later in
  wallruns. The city itself did not change.
- Old best times stay, and are easier to beat with the new dashes.

## Not checked

- Nobody has played this by hand, and there was no copy of the original to compare
  with. Whether it feels right is still to be judged.
- Automated runs never take the real mouse, so locking and freeing the pointer was only
  checked up to what the game asks Windows for.
- The new sounds have not been listened to.
- Multiplayer ran on one computer.
