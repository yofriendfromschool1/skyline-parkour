# Movement rules report

> Keys, vaults, climb boosts, dashes and downshifts have changed since. Current numbers
> are in [FIXES_REPORT.md](FIXES_REPORT.md).

What changed in the movement rules, measured before and after, and what was not
checked. "Before" is `backup/pre_1to1_movement`, run through the same measurements.

There was no copy of the original game to compare with. The targets are the
numbers in the request, converted at 0.3 m per stud. How it feels against the
original is for someone who knows it to judge.

## Before and after

| | Before | Now |
|---|---|---|
| Wallruns in one airtime | No limit: 8 in the test canyon | 2: one left, one right |
| Climb boosts in one airtime | Until stamina ran out | 2 |
| Wall climb while falling | Down to -16 m/s | Refused, unless wearing the Clamp Gauntlet |
| Wallrun, bare hands | 1.75 s | 1.35 s |
| Dropdown standing still beside a roof edge | 0 of 14,354 spots | 14,232 of 14,232 |
| Speed kept in a moving dropdown | Had to stop first | 75% |
| Fall forgiven after a dropdown | None | 7.3 m |
| Downshift | 27 m/s, Shock Boots only | 23 m/s, no gear, forward speed unchanged |
| Downslam | None | 31 m/s, 30% of forward speed kept |

The counts of roof spots differ because the city changed a little (see below).

### Climb boost height

Metres gained from grabbing the wall, looking up, bare hands.

| Kick after | 33 ms | 66 | 100 | 133 | 166 | 200 | 250 | 400 |
|---|---|---|---|---|---|---|---|---|
| Before | 2.8 | 3.2 | 3.4 | 3.6 | 3.9 | 4.1 | 4.4 | 5.2 |
| Now | 4.8 | 4.9 | 5.0 | 5.2 | 4.8 | 4.4 | 2.6 | 3.3 |
| Shown as | crisp | crisp | crisp | crisp | good | good | failboost | failboost |

Before, waiting was rewarded. Now a crisp boost beats climbing to the top first
(4.9 m against 4.2 m).

| Crisp boost by glove | Wraps | Carbon | Kinetic | Apex | Vanguard |
|---|---|---|---|---|---|
| Before | 3.2 | 3.2 | 3.2 | 3.2 | 3.3 |
| Now | 4.9 | 5.8 | 6.7 | 7.7 | 8.7 |

| Crisp boost by view | Level | 20 degrees up | 34 | 52 |
|---|---|---|---|---|
| Before | 3.2 | 3.2 | 3.2 | 3.2 |
| Now | 2.4 | 3.3 | 4.3 | 4.9 |

**Height combo** on one flat wall (WCB, SLJ with no keys, WCB, wallrun, SLJ):
14.1 m bare-handed, 21.3 m with Vanguard gloves.

### Jumps

| | Height | Distance |
|---|---|---|
| Jump at a run | 1.5 m | 7.3 m |
| High jump (`Charge`, `Up`) | 2.5 m | |
| Long jump (the same at an edge) | 1.2 m | 9.8 m, at 6.7 up and 15.0 forward: the 38 to 85 ratio |
| Slide jump at 10 m/s, at 17 m/s | 2.5 m, 3.6 m | 11.8 m, 21.4 m |
| Wall SLJ, no keys | 2.75 m added, whatever the climb was | none |

## Checks

| Check | Result |
|---|---|
| `cargo test --workspace` | 188 pass, 0 fail |
| `cargo clippy --workspace --all-targets` | 0 warnings |
| `cargo build --release --workspace` | 0 warnings |
| Crossings in the default city, real controller, new rules | 3,621 of 3,621 |
| The four time trials, 64 slightly different starts each | 256 of 256 finish |
| The four time trials on the game's own physics engine | all finish |
| Six other seeds | 1 or 2 failed crossings out of about 3,600 in five of them, none in the sixth; every trial works |
| Boost, dropdown and downshift seen by a second client over UDP | pass |

The rules themselves are in `crates/shared/tests/legacy.rs`: 45 tests, one or more
for every item in the request.

Frame rate at 2560x1440 on the RTX 5080: Rooftop Sprint on Ultra averages 180 FPS
(181 before). With the telemetry panel open it is 176. On High with the panel it
is 240. One frame took 8.2 ms with the panel open on Ultra; 144 FPS allows 6.9.

## What the city had to change

The generator only advertises crossings the runner can do. Under the new rules
about 350 of the old ones no longer worked:

- Climbs that meant catching a wall while falling. Roofs too high to reach by the
  edge now have a balcony and platforms, 341 more of them.
- Shafts taller than two boosts. They have a step to stand on halfway up.
- Two billboard runs over 27 m gaps. Those avenues have a bridge or a crane now.

## Decisions worth knowing

- **A failboost costs one of the two boosts.** It does leave the next climb open,
  as asked. If it were free, repeating it would climb any wall.
- **The plain wall climb is shorter:** 3.4 m, from 4.6 m. Otherwise climbing first
  and kicking late would still beat a crisp boost.
- **SLJ comes back with each boost or wallrun**, because the height combo needs two.
  Those are limited to two each, so this ends too.
- **Mag dash needs its arm.** If that arm's wallrun is gone, you get the bounce but
  not the dash.
- **The winch grappler gives no charges back,** and neither do cables, ledges or
  vaults. Only ground and springboards do.
- **Stamina no longer limits climbs, boosts or wallruns.** The budgets do. It still
  limits the charge sprint.
- **Straight off an edge, a dropdown has no direction along the wall.** The body
  stays by the wall and the 75% comes back on landing or with the next wall move.
- **A downshift is judged by the height it started from,** not by its own speed. It
  never makes a safe drop hurt.
- Players on the previous version cannot join: the network protocol number went up.

## Not checked

- Nobody has played these rules by hand. Inputs came from tests and the built-in
  runner, which times its boosts at about 60 ms every time.
- New sounds were not listened to.
- Multiplayer was tested on one machine.
- In one spot (roof 200, west side) a billboard stands too close to the edge for a
  dropdown.
