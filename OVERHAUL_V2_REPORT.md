# Accuracy, gear, character and graphics: second overhaul

Gear, gloves and flow have changed since: see [LEGACY_PARITY_REPORT.md](LEGACY_PARITY_REPORT.md).

What changed, how it was checked, and what has not been checked. "Before" is the
branch `backup/pre_accuracy_and_gears_v2`. Speeds and heights come from the test
suite, at 0.3 m per stud.

## Movement

| | Before | Now |
|---|---|---|
| Climb boost, direction | Holding W or strafing could fling you sideways | Straight up: 0 m along the wall, at most 0.45 m off it |
| Climb boost, falling | Worked on the way down | Refused, unless the Clamp Gauntlet is worn |
| Climb boost, crisp height | 5.8 m with Wraps, 10.4 m with Vanguard | 4.0 / 5.2 / 6.4 / 7.8 / 9.2 / 11.1 m from Bare Hands to Vanguard |
| Wallrun, longest | | 1.08 / 1.36 / 1.56 / 1.76 / 2.03 / 2.30 s for the same six |
| Bare wallrun dash from 10.7 m/s | 19 to 21.6 m/s | 14.3 m/s; four in a row end at 20.7 |
| Set-up dashes | | Slide jump 18.2, long jump 19.6, drop 20.4, Mag Dash 21.8, grapple 22.8 m/s |
| Charge | Could be hammered | Primed for 0.5 s, then a 1.35 s wait, with a bar on the HUD |
| Winch Grappler | Swung like a rope | Yanks in a straight line: 11.4 m in 0.46 s, 13 mm off it |
| Mag Rail bounce | One fixed direction | Goes where you look, turns the body once round, ready again after 1.5 s |
| Overdrive Stim | A timed boost | Stays in until you pull it. Late pulls recharge fastest; past 15 s it kills |
| Clamp Gauntlet | Hold on, slide down | Also runs up and down walls by view, and climbs while falling |

## Gear and slots

Four slots: right arm, left arm, back, legs. Bare Hands is a new lowest tier under
Street Wraps, which stays the default.

| New | Slot | What it does |
|---|---|---|
| Pulse Gauntlet | Left | 2 charges, 13.5 m/s each, any direction |
| Apex Wingsuit | Back | 12 s of flight that trades height for speed and back |
| Kinetic Resetter | Back | Every wall charge back, once per airtime |
| Spring Pack | Back | Up to 3 pads, about 7.6 m up; others can use them |
| Impact Boots | Legs | Unhurt from 13.6 m instead of 4.6 m. Moved here from the back |
| Pulse Thrusters | Legs | One jump in midair |
| Phase Boots | Legs | Blink up to 19 m to a hologram, every 4 s |

## Character and camera

A sculpted runner replaces the blocky one. In first person you see your own body,
which now hangs from the neck, so vaults no longer swing it across the view. `F5`
switches to third person. *Settings, Visuals* fades body and arms separately.

## Graphics

- Panes mirror the sky, the sun and two rows of buildings at any distance, and far
  rooms keep a warm or cool light, so distant towers no longer turn grey.
- Puddles on the roofs, cable rails, light trim, string lights, street wires,
  skylight bars, billboard frames, lit crowns and shafts of light under the lamps.
  None of it can be run into.
- Ultra drew a black band along the horizon: street haze beyond the shadow range
  took light and gave none back. The haze now stays inside that range.
- New grading for Day, Sunset and Neon Night.
- Speed lines from 18 m/s, shock rings and sparks, a glowing cable, a pulse cone,
  afterimages in the runner's shape, and dark plates behind loose HUD text.

Frames per second at 2560x1440, uncapped, RTX 5080, driver 621.47, 9 s runs of the
built-in runner on commit 7838b9a. Later commits only move the first-person body.

| | Low | Medium | High | Ultra |
|---|---|---|---|---|
| Sunset, course 1: average | 376 | 249 | 235 | 175 |
| Sunset, course 1: 1% low | 217 | 198 | 193 | 159 |
| Night, course 0: average | 376 | 248 | 234 | 173 |
| Night, course 0: 1% low | 216 | 198 | 194 | 155 |

Ultra on course 3 by day: 177 average, 158 for the 1% low. The slowest single frame
of any of these runs took 7.3 ms.

## Checks

| Check | Result |
|---|---|
| `cargo test --workspace` | 270 passed, 0 failed |
| `cargo clippy --workspace --all-targets` | 0 warnings |
| `cargo build --release --workspace` | 0 warnings |
| Crossings in the default city | 3,621 of 3,621 |
| Time trials, 64 runs each with varied input | 64 of 64 on all four |
| Six other cities | 6 crossings fail in total, as before |
| Server and two clients on one machine | Wingsuit, mag bounce, blink and springs seen by the other player |

The rules asked for, and the tests that hold them (`crates/shared/tests`):

| Rule | Test |
|---|---|
| No climb boost while falling without the clamp | `boosts`: `nothing_grabs_or_boosts_off_a_wall_while_falling` |
| Glove tiers scale the boost | `boosts`: `every_glove_tier_is_unmistakably_better` |
| Charge cannot be hammered | `dashes`: `charge_cannot_be_spammed` |
| Bare dash below Mag Dash | `dashes`: `a_bare_dash_is_a_modest_push`; `gear`: `mag_dash_is_the_fast_way_off_a_wall` |
| No sideways fling from a standing boost | `boosts`: `a_boost_needs_no_movement_keys_and_goes_straight_up` |
| Clamp runs walls vertically | `gear`: `the_clamp_runs_up_and_down_walls` |
| Straight grapple | `gear`: `the_winch_yanks_in_a_straight_line_and_never_swings` |
| Stim risk and reward | `gear`: `pulling_the_stim_late_is_the_reward_and_too_late_kills` |
| New gear | `kit`: 14 tests; `gear`: `impact_boots_take_nine_metres_off_a_fall` |
| New gear over the network | `crates/server/tests/multiplayer.rs`: 7 tests |

Pictures are in `build/qa_shots`: `sheet_v2_city.jpg` (day, sunset, night),
`sheet_body2.jpg` (character), `sheet_v2.jpg` (menus and HUD), `sheet_fx.jpg`
(effects), `sheet_net.jpg`, `sheet_net2.jpg` and `sheet_netb.jpg` (two clients).

## Not checked

- Nobody has played this by hand. Bots, tests and still pictures cannot judge feel.
- The new sounds (heartbeat, stim) were never listened to.
- The match with PARKOUR Legacy rests on the rules and numbers given, not on a
  side-by-side comparison.
- Multiplayer ran on one machine, not over the internet.
- Frame rates were measured on this one computer.

## Worth knowing

- The network protocol is now version 6: server and players all need this version.
- Old settings and profiles carry over. Shock Boots become Impact Boots on the legs.
- The tools' teleports moved to `F6` to `F9` and the runner to `F11`, because `F5`
  is the camera.
- Gliding and wingsuit flight end the combo.
- The low cable rails on some roof edges are only for show; you pass through them.
