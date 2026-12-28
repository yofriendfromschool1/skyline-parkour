# Every hand-tested bug fixed, houses one can go into, and a city by the sea

What the V7 goal asked for, what the game does now, how that was checked, and what nobody has
checked yet. "V6" is the branch `backup/pre_v7_interiors_realism_fixes`. All models, textures and
sounds are original and made by code in this repository; nothing of NVIDIA's is in git.

**In short:** every bug on the list is fixed and has a test. 40 houses can be gone into. The dark band, the
floating towers and the blue-white tiles are gone. The new look has a price: **V7 is 1.5 to 4% slower than V6**,
between 95 and 195 FPS at native or upscaled 1440p on Ultra, and takes 257 MB more video memory. Houses, doors and the
coast cost nothing; the surfaces, cars and the larger scene for rays do.

625 tests pass (572 in V6), clippy has no warnings, and both builds are clean: with NVIDIA's SDK, and from a
fresh copy without it. All 7,910 crossings of the default city hold, with clutter and without, and so do all
15 time trials, 15 missions, 6 races and 18 lessons.

## 1. Movement and gear

Every line is a test in `crates/shared/tests/v7_fixes.rs`.

| Bug | Now |
|---|---|
| Glove power fell back to 100% / 100% | It counts from the next moment and for good: through deaths, trials, lessons and a new life. The Adaptive Glove is worth 106% / 100% at level 12 and 309% / 178% in the sandbox, on the telemetry and on the wall |
| Charge lifted the glider | It pushes dead level. In 28 kinds of glide, charged at every chance, never 2 cm above the same glide without it |
| No way to switch the downslam off | *Settings, Gameplay, Allow Downslam* |
| Mag bounce dash flew off the wall | Less than 2.6 m away after half a second, 3.7 m after a whole one, as fast as before. Lean the view back and the wall is there again within 0.8 s |
| Turning round skidded | The opposite key has 97% of the pace the other way in the first tick on the ground, and 95% within a tenth of a second in the air |
| Wingsuit rolled the view, cost nothing, landed on anything | The horizon stays level. Falling drains it, faster the steeper. It lands as hard as it comes in; pull up, roll, wear boots or hit a mat, as after any fall |
| Grapple fall cancel was luck | A fifth of a second to press `Space` as you reach the wall, from any height. Too early, too late, aimed level or into the ground: dead |
| Cables caught any fall for nothing | They hurt or kill like the ground, unless `Shift` comes within 0.35 s before |
| Thrusters and Phase Boots kept the old fall | The fall begins anew where they are used |
| Walls and roof edges snagged | Nothing solid stands out of a facade. A hundred facades and a hundred roof edges are run and slid along in the test without a bump |
| No way to clear clutter | *Settings, Gameplay, Disable Props*, at once and while playing. All 7,910 crossings work without them too |

## 2. Doors and houses

`F` opens and shuts (*Interact* under Keybinds; the Thrusters' own key moved to `C`). Doors slide, swing or
break, for real: they are walls while shut. Everybody in a session sees the same ones, with a test over real
UDP. The network protocol is 13, so everyone needs this version.

**40 houses with 274 floors**, in all six districts: Downtown 9, Neon Midtown 9, Industrial 7, Starter 6,
Construction 5, Spire 4. Each has stairs, an open shaft to climb by wall jumps, and rooms of six kinds: lobbies,
offices, stores, arcades, parking decks and corridors made for wallruns. 11 glass bridges join pairs of them, and
109 large panes high up break for whoever runs at them. In `crates/shared/tests/v7_interiors.rs` a runner climbs all
40 by the stairs, all 40 by the shaft and crosses all 11 bridges, and tries to get stuck.

## 3. The look

- **Horizon.** One sea to the edge of the world, with waves, ships, buoys, bridges, headlands and a far city that stands
  on land. Sky and sea share one colour where they meet. `build/qa_shots/v7_horizon_fix.jpg` has your screenshot above
  and the same tower below.
- **Hours.** After sundown comes a blue hour, no longer purple; clouds are wisps and heaps lit from the sun's side.
- **Roofs.** Poured concrete, gravel in tar, bitumen, membrane or asphalt, with joints, stains, moss, gullies and
  mended cracks. Nothing repeats, there is no grid, and rain makes them mirror.
- **Facades.** Every house has habits after dark: one kind of lamp, floors to let, floors with the cleaners in.
  Columns of balconies, and holograms only in Midtown and Downtown.
- **Cars.** All six are new: wheel arches, shut lines, rims, strips of light, lacquer over the paint. The seven nearest
  light the road for real, without shadows; for the rest it is painted on.
- **Runner.** Threads and creases one can see, faded elbows and knees, single stitches along the seams, buckles, webbing.

Pictures, all from the final version but for the first half of the first: `build/qa_shots/v7_horizon_fix.jpg`,
`v7_rooftop_materials.jpg`, `v7_interior_doors.jpg`, `v7_character_cars.jpg`, `v7_settings_hud.jpg`.

## 4. Frame rates

2560x1440, Ultra, day, the built-in runner, no cap, no Frame Warp, RTX 5080. V6 built again and run in turns with
today's game in one sitting, two runs each, all with the window in front. Best average FPS, best 1% low in brackets; the two
runs never differ by more than 2 FPS.

| | Native | FSR 67% | DLSS Quality | DLSS Quality + Ray Reconstruction |
|---|---|---|---|---|
| Standard, V6 | 174 (151) | 198 (164) | 179 (159) | not for this mode |
| Standard, V7 | 170 (152) | 195 (161) | 175 (155) | |
| Ray Traced, V6 | 137 (122) | 183 (158) | 154 (138) | 113 (103) |
| Ray Traced, V7 | 132 (116) | 177 (156) | 149 (136) | 109 (101) |
| Path Traced, V6 | 118 (103) | 166 (146) | 142 (125) | 97 (88) |
| Path Traced, V7 | 115 (101) | 159 (141) | 137 (123) | 95 (88) |

Measured commit by commit in Standard, the houses and the coast cost nothing. The new surfaces, cars and runner first cost
5%; thinner cars from 75 m on and less work for what is finer than a pixel won more than half of that back. What is left in
Standard is the poured concrete in place of the tiles.

**From the street to the roof** of one Downtown house, standing still, native. V6 has no rooms to compare:

| | Street | Lobby | Third floor, at the window | Roof |
|---|---|---|---|---|
| Standard | 146 | 139 | 145 | 146 |
| Ray Traced | 110 | 93 | 106 | 110 |
| Path Traced | 100 | 85 | 99 | 98 |

In a lobby rays cost 15% more than on the street, probably for its many lamps and the marble that mirrors them; I did not
look further. Nor did I measure a run through a house in motion.

## 5. Memory

Fifty switches of preset, lighting and upscaling at 1920x1080:

| | After 10 switches | After 50 |
|---|---|---|
| V6 | 3,133 MB | 3,133 MB |
| V7 | 3,390 MB | 3,390 MB |

Nothing grows, in memory or in the number of pictures, meshes and materials. Clearing the props and putting them back ten
times leaves nothing behind either; that is a test.

## 6. What I changed that you might not expect

- **Gearless trials honour the glove you wear.** They used to make all gloves equal. That was the same thing
  as the reset bug: one could not be fixed and the other kept. Times made with better gloves are better times.
- **Fire escapes' landings and the kerbs of roofs are only to look at now.** They were what one caught on.
- **Avian is gone.** The game asks the same small collision world as the server and the tests.
- **Two old tests are looser.** A jump onto one metre of vent is tried up to 8 m away instead of 9, and may miss
  the middle by 0.6 m instead of 0.45: turning at once in the air makes the test's crude steering overshoot. The test
  that made all gloves equal in trials is gone, for the reason above.
- The first three milestones are one commit. Doors, walls and movement had grown into the same files.

## 7. What only a person can tell

I cannot play with a mouse. Please try:

- **Grapple fall cancel:** is a fifth of a second fair, or should it be wider?
- **Mag bounce dash:** it stays close now. Too close?
- **Turning at once in the air:** right by the rules, but does it feel weightless?
- **Wingsuit:** is the stamina enough for the flights you like?
- **Doors with a real opponent and real lag.** Tests cover two clients on one computer.
- **Wet streets at night:** the amber of the lamps is strong. It is one number if you want less.
