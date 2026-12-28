# A runner made of flesh and cloth, a picture turned to the mouse, and more frames

What the V6 goal asked for, what the game does now, how that was checked, and what nobody has
checked yet. "V5" is the branch `backup/pre_v6_character_mechanics_polish`. All models, textures and
sounds are original and made by code in this repository.

**In short:** all parts are done but one, which cannot be: **NVIDIA's own Reflex 2 is not in the game,
because NVIDIA has not published it.** Frame Warp is in, written for this game, and it is real: from
the mouse to the finished picture it takes 0.3 ms instead of 11 to 16. The movement faults are fixed,
the runner is modelled anew as a person, every screen is redone, shops have rooms behind their glass,
and native 1440p on Ultra went from 153 to 167 FPS in Standard, 113 to 128 in Ray Traced and 97 to
114 in Path Traced.

572 tests pass (521 in V5), clippy has no warnings, and both builds are clean: with NVIDIA's SDK, and from a
fresh copy without it. All 7,910 crossings of the default city hold, and all 15 time trials finish from
24 slightly different starts each.

## 1. Movement

Every line is a test in `crates/shared/tests/v6_mechanics.rs`.

| Asked for | Now |
|---|---|
| Mag bounce and wall jump without end | A wall jump was good once until the ground or an arm gave it back; that was the fault. Now only Charge and the rail's own 1.5 s hold a chain up. Five in a row climb 10 to 18 m of bare facade, and go along one too, on either side |
| Dropdown stamina | `Shift` held: arms hold on for 2.2 s, 3.3 s with Mag Rail or Clamp, with a gauge. Then they let go. A tapped dropdown is what it was |
| Crouching heals faster | Begins after 0.75 s instead of 3, and goes 2.75 times as fast. Only on the ground |
| `Ctrl` dive at any speed | At once, for as long as it is held. Forward speed stays, it can be steered, and the slower one is, the steeper: 6.7 m deeper than a fall after 0.6 s from a standstill, 1.3 m at full pace. It lands as hard as the height it came from, and makes no speed for vaults, gliders or anything else |
| Vaults over the edge of a roof | `Space` counts from 0.18 s before the wall to 0.16 s after it. 2,625 of 2,625 ways over an edge, at 18 to 35 m/s and up to 60 degrees askew, go flat into a slide |
| The same on the city's own houses | 3,023 of 3,059 tries (98.8%); it was 72 of 100. What is left mostly has something standing right behind the edge |
| Dropdown dashes | 1,152 of 1,152, single and double, with timing and angle varied; out of it at 19.3 m/s or more |

`Ctrl` after Charge is still a downshift. The network protocol is 12 now, so everybody in a session
needs this version.

## 2. The runner

The robot is gone. The new body is modelled as distance fields, turned into one skin and bent by 27
posed joints: a hoodie with a sewn hood, joggers, trainers, a gaiter, shades and a sling bag. Cloth creases
where joints bend, seams are cut into the net, and hands have fingers that close round what they hold.
All poses are new. Gloves are layers on that same hand; straps go round the sleeve.

Pictures: `build/qa_shots/v6_character_sheet.jpg` (five sides), `v6_dive.png`, `v6_speedvault.png` and
`v6_ledge_speedvault.jpg` (the edge of a roof at dash speed, in eight moments).

## 3. Screens

One language for all of them: smoked glass that really blurs the city behind it, spaced capitals, key
caps, medal places, colours that glide. *Gear & Gloves* has a studio with its own lamps and a camera for
every slot, and compares what you point at with what you wear. The display hides what has nothing to say.

**A display at rest does nothing.** It used to touch 23 things in every picture while standing still.
A test now counts for a second: no text, colour or layout is written, with telemetry only the seconds.

## 4. Reflex 2 and Frame Warp

**The official one.** Looked for on 28 December 2026, in the SDK and on the web:

- Streamline 2.14.16, the newest public SDK, knows only the *name*: a feature number
  (`kFeatureLatewarp`) and five markers, all behind a switch that is off. There is no
  `sl.latewarp.dll`, no header and no guide, so there is nothing a game could call.
- NVIDIA shipped it on 10 December 2026 in one game, *THE FINALS*. A public SDK is still announced as
  coming.

Sources: [VideoCardz](https://videocardz.com/newz/nvidia-reflex-2-remains-unreleased-18-months-after-announcement-rtx-owners-still-waiting),
[TLDR Daily](https://tldrdailynews.com/news/technology/technology/nvidia-launches-reflex-2-with-frame-warp-in-the-finals-cutting-latency-by-74percent-74opvg22jk),
[HWBusters](https://hwbusters.com/news/nvidia-reflex-2-is-18-months-old-and-still-hasnt-shipped/),
[NVIDIA](https://developer.nvidia.com/reflex). So the switch says *Frame Warp: On (Native GPU)* and nowhere
"Reflex 2".

**Ours.** A thread of its own reads the mouse and keeps the sum in memory the card can look into. When a
picture is finished, the card takes the newest sum and turns the picture by what came since. Hands and
body stay in place, near things move against far ones as they should from behind the runner, and the
display is laid on top afterwards.

New since its first version: the city is drawn from the start *as it will be seen when it is done*. The
hand mostly goes on as it went, and the card tells how long pictures take. Without that a fast turn left a
strip of several degrees at the edge that had to be made up. The game itself never hears of the guess, and
what is shown is still where the mouse is, to the count.

**Latency**, 2560x1440, Ultra, a machine's hand swinging the mouse, from input to the finished picture,
median (99% in brackets), milliseconds:

| | Off | On | On + Input Pacing | with Frame Warp: mouse | with Frame Warp: keys |
|---|---|---|---|---|---|
| Standard | 16.9 (21.6) | 11.0 (12.8) | 11.1 (12.9) | **0.31** (0.33) | 11.4 (13.4) |
| Ray Traced | 24.9 (29.9) | 16.1 (18.2) | 14.1 (16.2) | **0.32** (0.34) | 14.3 (16.5) |
| Path Traced | 30.5 (34.7) | 19.5 (23.7) | 16.0 (19.5) | **0.32** (0.34) | 16.2 (19.9) |

What these are and are not: the time until the card is done, not until light leaves the screen, which adds
the same to all of them. Frame Warp turns the view and nothing else: a jump or a step is as late as before.
It costs 2 to 4% of the frames.

**What the edges look like.** Tests run the shader itself on the card: at rest not one bit changes; 15 and 30
degrees land within a thousandth of what the next picture would show; hands leave no copies; no pixel is
black. How much is left to turn, and so to make up:

| Hand | Counts of the mouse that came during a picture | Of these not foreseen |
|---|---|---|
| 9,000 counts a second, steady | 97 | 7 |
| Swinging with 9,000, one and a half times a second | 61 | 8 |
| Swinging with 9,000, three times a second | 59 | 13 |
| 3,000, once a second | 20 | 2.5 |

What is still missing is folded in from inside the edge like a mirror, for one picture. In the worst one I
caught, in a wild swing, that was a strip of 4% of the width: `build/qa_shots/v6_flick.jpg`, bottom left.

## 5. Graphics

- **Shops.** The flat yellow panes are gone. 26,000 shops have a frame, mullions, a plinth and a door before
  a room with shelves, goods, dummies and lamps, with grime on the glass and posters behind it.
- **AgX** in place of ACES. The engine's own contrast takes the same off everything dark until shadows are
  pure blue; ours is a power around middle grey and clips nothing. Night streets keep their asphalt.
- **Clouds** with dark feet, folds, anvils and a silver edge before the sun. Under a closed sky the dark band
  above the sea is gone, and the sky no longer jumps when a new map of it is ready.
- **Corners** are shaded closer and with less thickness to them.
- **Fast turns with rays:** what rough metal mirrors is an even mean of all pictures there were, and is only
  held to neighbours that had a ray themselves. The grain in turns is mostly gone.
- **Stains, puddles and tar lines** on roofs had straight edges where the pattern broke off. They do not now.

Before and after side by side: `build/qa_shots/vs.jpg` (Standard), `vspt.jpg` (Path Traced), `vsr.jpg` (roofs).

## 6. Frame rates

2560x1440, Ultra, day, the built-in runner, no cap, RTX 5080 at 1.8 GHz. V5 built again and run in turns
with today's game, in the same sitting. Average FPS, 1% low in brackets:

| | Native | FSR 67% | DLSS Quality | DLSS Quality + Ray Reconstruction |
|---|---|---|---|---|
| Standard, V5 | 153 (121) | 175 (128) | 158 (128) | not for this mode |
| Standard, V6 | **167** (131) | **182** (137) | **166** (127) | |
| Ray Traced, V5 | 113 (101) | 148 (120) | 129 (107) | 104 (94) |
| Ray Traced, V6 | **128** (108) | **165** (123) | **148** (117) | **111** (99) |
| Path Traced, V5 | 97 (86) | 134 (108) | 118 (101) | 87 (79) |
| Path Traced, V6 | **114** (100) | **153** (120) | **134** (110) | **94** (85) |

- Other programs used the card on and off, which can only slow a run down. Averages and lows are the best of
  two runs with the final version for V6, and of two to six runs for V5; only runs whose window stayed in
  front count. Runs of the same mode lie within about 4 FPS of each other.
- That is 4 to 18% more in every mode. Standard with an upscaler gains least: there the processor begins to
  set the pace.
- *Ray Reconstruction* still costs more than it gives: NVIDIA's network alone takes 3.5 ms. It is there
  for the picture.

Where the frames came from:

| | Before | Now |
|---|---|---|
| Triangles in view | 7.1 million, over half of them cars a few pixels wide | 3.6 million: far cars have 2,600 or 900 in place of 10,000 |
| Street haze | 0.58 ms | 0.32: it was marched twice, the second time for lamps nobody has |
| Map of the clouds | 0.33 ms | 0.12: at the clock's pace, not at the frame rate's |
| Rays for sun, mirrors and softening (Ray Traced) | 2.05 ms | 1.49: what has long been in the sun or out of it is asked every other picture, and light is softened only where something is unsure |
| Shadow maps under rays | 0.45 ms | 0.24: only the haze still reads them |

## 7. Memory

The soak switches preset, lighting, upscaling and now Frame Warp round and round, 50 times.

| Window | V5 | V6 |
|---|---|---|
| 1280x720, as in the last report | 3,045 MB | 3,035 MB |
| 1600x900 | 3,138 MB | 3,128 MB |

Nothing grows after the first 20 switches, in memory or in the number of pictures, meshes and materials.

## 8. Found on the way

- **One seed in fifteen crashed the game and the server** at the start, in V5 as well: a course wanted to
  begin on a roof whose only neighbour leads nowhere. Fixed; 67 seeds are made in a test, and the default
  city is the same to the last crossing.
- A course's start ring stood in the middle of the loadout studio, and it rained in there.

## 9. What only a person can tell

I cannot play with a mouse. Please try:

- **Frame Warp by hand.** Numbers and still pictures are good. Whether it *feels* direct, and whether
  anything swims at the edge of the view in the wildest flicks, only you can tell. *Settings, Graphics,
  Frame Warp* switches it live.
- **The bounce chain**, and whether 0.35 s for the wall jump after a bounce is the right room.
- **Dropdown stamina:** whether 2.2 s are enough, and whether the gauge is easy to see.
- **The dive**, most of all from low speed, where it is steep.
- **Vaults over edges** with real timing.
- **The new colours** on your screen, above all in full sun and at night.

**Known and left as it is**

- Frame Warp turns the picture but does not move it: running forward is as late as the keys.
- Names and distances over the city belong to the drawn picture. In a wild flick they can be off by what was
  not foreseen, for one picture.
- About one try in a hundred over the edges of real roofs still fails, where something stands right behind.
- In cities from other seeds up to 0.5% of the crossings may fail. The default city has none.
- The engine sometimes logs that something it wanted to tidy up is already gone when graphics modes are
  switched. It comes from its own sharpening pass and does no harm.
