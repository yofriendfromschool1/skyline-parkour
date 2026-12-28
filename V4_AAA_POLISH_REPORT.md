# Memory, movement, light, streets and screens

What the V4 goal asked for, what the game does now, how that was checked, and what nobody
has checked yet. "Before" is the branch `backup/pre_v4_aaa_and_fixes`. All models,
textures and sounds are original and made by code in this repository.

**In short:** the memory leak and the menu flicker are gone, every point from hand-testing
has a strict test, Path Traced is a tier of its own, and FSR 1 is real. There is no DLSS
and no frame generation; see below. The richer city costs frames: at native 1440p on Ultra
about 18% in Standard, 25% in Ray Traced and 30% in Path Traced. FSR at 67% wins that back
in all three.

433 tests pass, clippy has no warnings, the release build is clean. All 3,621 crossings of
the default city and all four time trials (64 of 64 runs each) hold.

## 1. Memory and menus

| Asked for | Cause and fix | Checked by |
|---|---|---|
| Out of memory in `ui_material_bind_group` | Not the menus themselves: the engine dropped system fonts after two idle frames and loaded them again under a new number, with new 1 MB glyph pictures each time. Fonts are now loaded once and held | 40 switches of preset and lighting on the card: 2,706 MB, then 2,709 MB. Pictures stay at 105 |
| Bounded assets | Nothing grows from round to round, also without a card, on every test run | `soak::tests`, `--soak 40` |
| Settings flicker between two rows | The note under the list grew to two lines and pushed the rows away from under the pointer. Its space is fixed now | `hovering_never_flickers_*`: the pointer goes over every pixel row |

Meshes and materials move by up to eight with the cars that are near; the soak allows less
than what one lost thing in every second switch would add up to.

## 2. Movement, from hand-testing

Every line is a test in `crates/shared/tests/handplay.rs`.

| Asked for | Now |
|---|---|
| Wallruns sink, never climb, but with the Clamp | They only ever go down. Bare hands looking up: -0.84 m over a run. Clamp: +4.60 m up, -7.08 m down |
| Mag Rail level | Dead level |
| Kick where you look | Within 0 degrees of the view when it points away from the wall; looking along or into the wall it still leaves at 1.9 m/s |
| `hold_to_wallrun` | On by default. Off: one press to run, one to kick |
| Smaller Mag Jump | 4.6 m/s off the wall, 3.3 m away at most, back on it after 0.89 s |
| Best gloves 14 to 16 m | 15.5 m at 64 ms |
| Fast legs slow down | 13 m/s to a run in 0.23 s, 20 in 0.37, 26 in 0.42, 34 in 0.47. A slide keeps it |
| A coil never blocks a wallrun | The wall is caught 0 ms later than without |
| Ledge vaults and the Dropdown Dash | Ledge speed vault: 14.9 m/s on, 5.6 up. Dropdown, wall jump, wallrun, ledge vault, slide: 25.1 m/s, 25.9 with a double wallrun |
| Slower grappler, no jump exploit | 10.5 m in 0.79 s, 14.1 m/s at most. Jumping during the pull adds nothing except as the timed dash |
| Wingsuit Charge and gauge | Charge fires it forward; the gauge says 9.0 s and it lasts 9.0 s, 7.0 and 7.0 for the glider |
| Thrusters setting | The chord, or a key of its own |
| Ropes 26 to 30 m, together 44 to 50 | 28 m and 47 m; Anchor Hook on the left mouse button |
| Zipline poles near you, uphill needs a run | Within 2.8 m. A run-up of 6 m/s gets 9 m up a 40 m cable, 14 m/s gets 28 m; the Mag Rail pulls all the way at 19 m/s |

The Spire trial takes the built-in runner 88 to 101 s, longer than before, because speed no
longer coasts along on legs. Best times from older versions may be out of reach there.

## 3. Light

| | Standard | Ray Traced GI | Path Traced |
|---|---|---|---|
| Sun | Shadow maps | Rays | Rays, two for each pixel |
| Bounced light | An even guess | One bounce | Goes on until it is gone, through a table of light kept in the world |
| Neon and street lamps | Painted pools | Painted pools, some glow | Real lamps: they light road, cars and walls, and things throw shadows |
| Mirrors | What is on screen, else a soft panorama | Real, behind you too | Real, and mirrors in mirrors |

- **Noise:** light is averaged over time and smoothed only as far as it still varies. Edges
  of shadows stay sharp in all three modes.
- **Your runner in the glass** is whole at 0.6 m in both ray modes. It used to be cut out by a rule about
  distance; now the hands before your eyes are known by a mark in their material.
- **Eyes adapt** in both ray modes, or shaded lanes would be too dark to play in.
- Neon and daytime shop windows are brighter than they would be in earnest. That is a
  choice for looks.

### Upscaling

FSR 1 (EASU and RCAS, from AMD's published source under its MIT licence) at 77, 67, 59 and
50%. Menus and gauges stay native. It enlarges single pictures: at 50% far towers get soft.

**DLSS is not in the game.** Bevy has a module for it (`bevy_anti_alias`, feature `dlss`), but the crate
beneath it does not build here: it stops at "DLSS_SDK environment variable not set". It
needs NVIDIA's DLSS SDK, which has a licence of its own and may not be put in this
repository, and the Vulkan SDK and clang. None of them is installed. So there is no switch
for it, instead of one that does nothing.

**Frame generation is not in the game either.** `wgpu` gives no access to the swap chain
that DLSS 3 or FSR 3 frame generation needs. Smooth Motion in the NVIDIA App does something
like it from the driver on RTX 50 cards; it was not tried here.

## 4. The city

- **Clouds** are volumes, marched into a map of the whole sky a few rows a frame: 0.26 ms.
  They drift, are seen in glass, and shade the streets. Standard and Ray Traced agree on
  where (correlation 0.97 between how both change in 40 s).
- **Six vehicles** (sedan, taxi, coupe, hatchback, van, bus) with turning wheels and brake
  lights. Traffic rides a green wave, so crossing streams never meet, and the signals are
  true; a test follows both through a whole cycle.
- **Streets** have four lanes, crosswalks, kerbs, drains, patches, 872 trees, benches and
  bins. Trunks, benches and bins can be bumped into.
- **Roofs** are laid in one of five ways each. Roads, pavements and walls are worn at
  several scales. Solar arrays, air handlers and conduits stand clear of every line.
- **Colours:** one quiet awning colour per house, one main colour of neon per district.
- **Hands** at 50% are one clean layer.

## 5. The screen

One set of panels, bars and type for HUD, pause, settings and loadout. No shadows behind
letters; a test checks that every word stands on a panel. Speed, flow and vault share one
panel, slots, level and gear key another.

## Frame rates

2560x1440, Ultra, day, built-in runner, no cap, RTX 5080, all in one sitting, two rounds
that differ by 2 FPS at most:

| | Before, native | Native | FSR Quality (67%) | FSR Performance (50%) |
|---|---|---|---|---|
| Standard | 152 | 124 | 152 | 167 |
| Ray Traced GI | 118 | 88 | 120 | 139 |
| Path Traced | 102 | 71 | 103 | 124 |

The card ran at 1.79 of its 3.09 GHz the whole time, held there by something outside the
game. Without that these should be higher.

## Found on the way

- **The city came up half built.** The card builds the renderer's passes one by one, and
  for the first seconds the game showed a world without light, sky or walls. That was so
  before this goal. A curtain now waits until nothing is missing: 0 of 16 starts
  incomplete, against up to 5 of 8 before.
- **FSR at 50% took pieces out of far towers**, by a texture setting of mine from earlier
  in this goal. Fixed.
- **89 street pads stood on the road** after it was widened, and the first repair quietly
  left out 106 of them. Counting against 3,621 showed it. All are back.
- A place I tuned light by turned out to be inside a building. What had been changed for it
  was judged again at real places, and pictures from inside walls are now refused.

## Not checked, and limits

- **Nobody has played this by hand.** All of it was driven by tests, the built-in runner
  and screenshots. How it feels is yours to judge.
- Sounds were not listened to.
- Standard mode still mirrors a soft panorama where the screen has nothing to show. For
  true reflections use a ray mode.
- Cars cannot be bumped into.
- In six other cities 5 of 21,599 crossings fail, as before. All their trials work.
- Everyone needs this version: the network protocol went from 8 to 9.
- Real network play was tried with three clients on one machine only.

## Pictures

In `build/qa_shots/`: `v4_1_shadow_edge.jpg` (edges), `v4_2_3.jpg` (hands at 50%, glass up
close), `v4_4_modes.jpg` (Standard, Ray Traced, Path Traced), `v4_5_clouds_cars.jpg`
(clouds and cars by day, at sunset and at night), `v4_6_flight_gauge.png` (the glider) and
`v4_6_graphics_menu.png`.
