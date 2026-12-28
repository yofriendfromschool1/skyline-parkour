# DLSS, streets that live, a bigger city, and things to do in it

What the V5 goal asked for, what the game does now, how that was checked, and what nobody
has checked yet. "Before" is the branch `backup/pre_v5_dlss_content`. All models, textures
and sounds are original and made by code in this repository.

**In short:** all five parts are done. DLSS Super Resolution and Ray Reconstruction are real; DLSS 5
Neural Rendering cannot be had yet and has no switch. The city is more than twice as large, with
traffic, weather and hours, and still faster than before: native 1440p on Ultra went from 128 to 152
FPS in Standard, 90 to 112 in Ray Traced and 72 to 95 in Path Traced. Standard is back where it was
before the V4 goal; the ray traced modes have won back about four fifths of what V4 cost them.

521 tests pass, clippy has no warnings, the release build is clean. All 7,910 crossings of the
default city hold, and all 15 time trials finish from 24 slightly different starts each.

## 1. Upscaling and DLSS

| Asked for | State |
|---|---|
| Going back to *Off* stayed blurry | Fixed. The engine measures a camera again when its window changes, not when it is handed another target, so cameras changed in the main menu kept the small size. Native, FSR at 50%, native again: the picture is 0.3 of 255 away from one that never left native, while FSR at 50% itself is 1.9 away. `interface` tests go through the switch on both screens |
| DLSS Super Resolution | Real, on NVIDIA's own library (SDK 310.9.1) through `dlss_wgpu`: DLAA, Quality, Balanced, Performance |
| DLSS Ray Reconstruction | Real, in Ray Traced and Path Traced, a switch of its own |
| DLSS 5 Neural Rendering | **Not in the game, and there is no switch for it.** See below |
| Frame generation | Not in the game |

**DLSS 5.** NVIDIA has announced it. The public Streamline SDK (2.14.16) knows its *name*: a
feature number (`kFeatureDLSS_NR`, 1004) and names for its buffers. It has no plugin, no runtime
and no guide for it, so there is nothing a game could call. A switch would have been a label
without anything behind it, so there is none.
Sources: [NVIDIA forum 384226](https://forums.developer.nvidia.com/t/384226),
[NVIDIA forum 387382](https://forums.developer.nvidia.com/t/387382).

**What to know about DLSS in this repository**

- NVIDIA's SDK and DLLs are not in git. `scripts/get-dlss.ps1` fetches them into `vendor_sdk/`,
  which git ignores. Building with them means accepting NVIDIA's licence.
- A build without them works, and says in the menu why DLSS is missing.
- If you hand the game to somebody with DLSS in it, `nvngx_dlss.dll` and `nvngx_dlssd.dll` have to
  sit beside the program, and NVIDIA's licence has terms for that. Read them first.
- NVIDIA's library may ask NVIDIA's servers for newer models when the game starts. The number it
  is given for the game is a random one that says nothing about you.

## 2. Movement

Every line is a test in `crates/shared/tests/v5_parity.rs`.

| Asked for | Now |
|---|---|
| Speed vault adds no speed | 6 to 28 m/s in, the same out within 0.12, nothing upward, and it still turns to the view |
| Edge jump | 1.75 times the speed right at the edge, up to 18.7 m/s; two steps too early it is a plain jump. The uncapper lifts the limit |
| Jump on the flat at speed | 1.5 m at a run, up to 4.2 m the faster one is; over 7 m with the uncapper |
| Air drag | Nothing for 0.45 s, then what is above a run fades: 20 m/s is about 14 after 3.5 s. Never below a run |
| Slide stamina | 1.5 s with the Runner Glove, less bare, 0.8 s more and up with the best; half as long again with Mag Rail or Clamp. Back in 2.2 s, at once by a grapple in a slide |
| Roll in milliseconds | Crisp to 110 ms: no cost. Early to 380 ms: ever worse. Late to 100 ms after: about half. The number on the screen is within 12.5 ms, one and a half steps of the simulation |
| Fall damage | Free to 13 m, 81 of 100 at 28 m, deadly from 31.5 m; with a crisp roll from 50 m |
| Hurt legs | 75% of the pace at half health, 56% near the end; heals from 3 s on. Can and stim heal at once |
| Winch | One tap. 14.5 m standing, 19.3 at a run, 24 at most. A deadly fall is only stopped by aiming down and forward and being on a wallrun at once; a grapple alone never saves |

## 3. Streets, weather, hours

- **Traffic:** 2,400 cars, vans and buses in all six districts. They follow from the seed and the
  clock of the world, so two players see the same car within 4 cm without any of it being sent.
  They stop at red, queue, turn and change lanes. The front of a moving one kills, a standing one
  can be vaulted, and roofs can be ridden. Every street crossing in the city was run at four
  different moments among the cars (1,296 runs, 106 met a car); all get across.
- **Weather:** clear, overcast, rain, thunderstorm, snow, or one after another. Wet roofs and roads,
  rings in puddles, lightning that lights the city and thunder that arrives as late as it is far,
  snow that lies on roofs and ledges.
- **Hours:** the sun rises, crosses and sets, the moon and stars follow, lamps and windows come on
  at dusk. A cycle of the length you choose, or any hour held still.

The host of a session sets both for everybody in it.

## 4. The city and what there is to do

1.8 by 1.8 km (was 1.2), six districts: Starter Plaza, Downtown, Industrial with the Waterfront,
Neon Midtown, the Megatower Site and the Spire. 7,910 crossings (was 3,621).

| | |
|---|---|
| Time trials | 15, each with a board without gear and one with; medals bronze to master; own ghost and a pacer; splits at every ring |
| Missions | 15: couriers, climbs, combos, and runs without gear or damage |
| Races | 6, alone against three runners of the house, or over UDP with a lobby and one common start |
| Tutorials | 18 lessons in three stages, naming the keys you really have |
| Keys | `B`, `M`, `N` for the boards, `F4` to start again |

Medals go by the built-in runner's own time on the course: bronze 1.8 times it, silver 1.35, gold
1.08, master 0.9. Nobody has yet tried whether that feels right by hand.

## 5. How it looks

- **Runner:** ripstop cloth with sewn seams and worn places, tape that throws light back, a harness
  with pouches and a carabiner, trainers with working ankles and a sole in contrast, a helmet with
  a glass visor.
- **Roofs:** air handlers behind mesh with a duct that bends down, ribbed tanks on steel trusses,
  satellite dishes, netting on scaffolds, fire escapes one can stand on.
- **Streets:** glass bus stops with lit posters, vending machines, lamps with glass bowls, and signs
  over the road where districts meet.
- **Screen:** bars that are full or over fade away, `F10` or `H` hides everything, an optional pill
  shows FPS and delay, drawn symbols for all five gear slots.

## 6. Frame rates

2560x1440, Ultra, day, the built-in runner, no cap, RTX 5080. "Before" is the branch from before this
goal, built again and run in turns with today's game. Average FPS, 1% low in brackets:

| | Native, before | Native, now | FSR 67%, before | FSR 67%, now | DLSS Quality, now | DLSS Quality + Ray Reconstruction, now |
|---|---|---|---|---|---|---|
| Standard | 128 (110) | **152** (122) | 157 (127) | **172** (131) | 156 (122) | not for this mode |
| Ray Traced GI | 90 (72) | **112** (102) | 125 (105) | **146** (119) | 127 (107) | 101 (96) |
| Path Traced | 72 (63) | **95** (83) | 110 (98) | **129** (106) | 115 (99) | 84 (80) |

For comparison, before the V4 goal native ran at 152, 118 and 102, in a city half as wide, without
traffic or weather, measured on another day.

What to make of it:

- **DLSS is not the fastest here.** Its network costs card time of its own, so FSR at 67% gives more
  frames. DLSS gives the better picture: at Quality it keeps as much fine detail as native (17.4
  against 17.1 on my measure), FSR 67% has 14.2 and FSR 50% has 10.1. In Standard DLSS Quality gains
  only about 4 FPS, so *Native* is the better choice there.
- **Ray Reconstruction costs frames.** With it both ray traced modes are slower than native without
  DLSS. It is there for the picture, not for speed.
- **How sure this is.** Other programs used the card on and off. They can only slow a run down, so each
  number is the best of 1 to 5 runs whose window stayed in front; good runs of the same mode lie within
  about 4 FPS of each other. The card ran at 1.8 GHz the whole time, as in the last report; if something
  outside the game holds it there, more is possible.

Where the frames came from: the city is drawn in squares, plain at a distance and fine near you;
shadows and rays have simpler shapes of their own (10.1 to 3.9 million triangles for rays); rays go
where the picture is still unsure; light shafts take six steps instead of ten, a mean difference of
0.4 of 255. Pictures from before and after were compared along the way.

## 7. Memory

The soak switches preset, lighting and upscaling round and round, FSR and DLSS included. After the
first 20 switches it takes 3,046 MB on the card, after 50 it is 3,045 MB, with the same number of
pictures and materials. That is about 340 MB more than before, for the bigger city.

## 8. What only a person can tell

Numbers are checked; whether they feel right is not. I cannot play with a mouse, so please try:

- **Rolls.** 110 ms for a crisp one, and what an early one costs.
- **Edge jumps.** Whether one step from the edge is easy enough to hit at a run.
- **Air drag.** Whether long glides without gear feel heavy now.
- **Slides.** 1.5 s with the Runner Glove, and the braking when they run out.
- **The way out of a deadly fall with the winch.** It is narrow on purpose. Is it too narrow?
- **Medals.** Gold and master come from a machine's time. By hand they may be too soft or too hard.
- **Ghosts and pacers** beside you at speed: helpful, or in the way?
- **DLSS in motion.** Still pictures were compared, and runs measured. Whether fast turns smear is for
  eyes to judge, with Ray Reconstruction most of all.
- **Races with real people** over the internet. They were tested with several clients on one computer.
- **Cars by ear.** Whether you hear one coming in time.

**Known and left as it is**

- Switching between the ray traced modes takes half a second to three quarters while shapes for the rays
  are built.
- Cars stop for signals and for each other, not for you: whoever stands on the road is run over.
- In cities from other seeds up to 0.5% of the crossings may fail. The default city has none, and
  all trials, races and missions work in the seven seeds tried.
- The engine sometimes logs that something it wanted to tidy up is already gone when graphics modes
  are switched. It comes from its own sharpening pass and does no harm.
- Everybody in a session needs this version: the network protocol is 11 now.
- Your best times on the four old trials are kept where the course still has as many rings. They were run
  under other rules, so some may be hard to beat now.
