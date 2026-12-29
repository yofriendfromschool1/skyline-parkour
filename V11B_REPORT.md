# V11b Report — *PARKOUR Reborn* Beta & Dense *City of Vera* Parity

Backup branch created prior to changes: `backup/pre_v11b_reborn_vera_parity` (`080151c`).  
Legacy mode remains untouched and 100% green. All assets, textures, shaders, brands, and SFX are 100% clean-room original.

---

## Milestones Delivered

- **M1 — Movement Tech & Physics (`13928ac`):**
  - **Afterboost System:** Instant **`1.15×`** speed boost inside the sweet-spot window (`afterboost_hud()`); mistimed presses grant no boost.
  - **Powerslide (`RMB + Shift`) & Cancels:** `1.5×` speed burst with steep flat-ground decay, ledge cancel (coyote Afterboost), and vault redirect cancel.
  - **Wumpy, Gumpy, God Gumpy & Mumpy:** Upward-velocity long-jump momentum stacking with wall boosts, grapplers, and Launch Rail.
  - **Freeflow Suite:** Boing (wallbounce), Capy & Zigzag (`W-S` height trade), Cornercut (90° rapid dual wallrun), Sidestep (`RMB + A/D + Jump`), Coil Slide Ending (CSE) & Coil Trimp stacking, Wallrun Dive, Dropkick (glass smash + `2.8 m` Tag reach), rooftop `WaterPool` fall-damage cancel, and interactive `Lever` -> `DoorKind::Blast` gating.
- **M2 — Complete Reborn Beta Gear Kit, Showroom & Tech HUD (`9c856c1`):**
  - **Gloves:** `Drifter Glove` (+38% wallrun duration, 3 wallruns/airtime) | `Climber Glove` (+26% wallboost, +45% wallclimb).
  - **Primary Mobility (`E`):** `Yank Grappler` (Tiers I–III, coyote triple-grapple, `WaveDash`) | `Swing Grappler` (Tiers I–III, pendulum swing, `Windmill`, `SwingKick`) | `Launch Rail` (wallrun reset + 100% speed burst, `MagBoing`/`Mumpy`/`MagTrimp`) | `Spring Hook` (ledge-hold launch + midair fall-catch clutch).
  - **Cable & Traversal (`R`):** `Zipline Hook` | `Cable Glider` (motorized uphill/downhill cable + canyon glide).
  - **Utility (`V` / `X`):** `Binoculars` (live laser rangefinder & elevation readout) | `Adrenaline Surge`.
  - **HUD & Showroom:** Top-center horizontal **Afterboost sweet-spot timing bar**, crimson Powerslide speed bar, full **REBORN KIT** Showroom (`Tab`), zero Legacy string bleed. Fixed `stow_kit()` bug where Reborn `scoped`, `Glide`, and `Tether` states were cleared on the tick after activation.
- **M3 — Dense *City of Vera* Rebuild & *The Foundry* (`2d23b35`):**
  - Packed **`50 m` inner core pitch** (`9–15 m` vertical skyscraper canyons) and **`76 m` outer ring**, strict AABB reservation, zero empty dead plazas (verified by grid density test: `>= 95%` within `22 m`).
  - Expanded billboard atlas to **`4×4` (`SIGNS = 16`, `VERSION = 15`)** with 8 clean-room Vera brands (`PRK TECH`, `SKYARC`, `REFLEX`, `VERA TRANSIT`, `HELIOS`, `POLARIS`, `AEROFLOW`, `FOUNDRY`), dense Vera holographic canyon billboards (`holo.rs`), and bright turquoise rooftop swimming pools (`WaterPool`) rendered in both raster and RT/PT.
  - Built **6 signature climbable landmarks** + Helios Apex Spire (`308 m`): **Skyline Hub / Crystal Plaza**, **PRK Tech Tower** (`94 m`), **Apollo & Crest Towers** (`152 m` / `164 m` twin interconnected towers), **Fragment Sector**, **Polaris Spire** (`234 m` deep-cobalt & cyan), and **The Foundry** (`304 m` warm amber industrial mega-tower with enterable Reactor Core hall, 2 giant `4.2 m` spinning wind-tunnel updraft fans, crawl vents, 2 interactive red levers opening 2 armored `DoorKind::Blast` gates, skylight bays, and warm amber lighting).
- **M4 — Verification, Visual QA Polish & Benchmarks:**
  - Added `udp_two_clients_reborn_tag_dropkick_extends_reach` in `crates/server/tests/v10_multiplayer_modes.rs`.
  - Added `--ui reborn_tech`, `--ui reborn_kit`, and `--ui foundry` QA hooks in `crates/client/src/debug.rs`.
  - Visual QA polish pass: eliminated Foundry dark-metal RT GI firefly speckle via matte concrete/steel hall surfaces (`0.50..0.58`), perimeter daylight skylight bays, and 3 warm amber `PointLight` fills (`CityPart`); blocked exterior `holo.rs` bleed within `62 m` of Foundry; brightened turquoise pools and expanded pool/billboard/fan density; widened glass atrium corner piers with mid-level fascia ring; added `Visibility::default()` to `LeverHandle` to clear Bevy `B0004` warnings.

---

## Verification Gate

- **`cargo test --workspace`:** **709 passed, 0 failed** (including `v11b_reborn_tech` 7/7, `v8_reborn` 5/5 with 33/33 crossings & all 16 Reborn Time Trials, `v9_reborn_pure` 6/6, `v10_world` 3/3, `v11_fixes` 4/4, `v10_multiplayer_modes` 3/3 incl. Dropkick Tag UDP sync, `client` 182/182 incl. `reborn_hud_and_loadout_have_zero_legacy_bleed`, and all Legacy tests).
- **`cargo clippy --workspace --all-targets -- -D warnings`:** **0 warnings**.
- **Dual Release Builds:**
  - Default DLSS build (`target/release/`): **OK**
  - Portable non-DLSS build (`target-portable/release/`): **OK**
- **50-Switch VRAM Soak (`--solo --mode reborn --soak 50 --windowed 1280x720`):**
  - `soak: PASSED +4.4 MB, assets [167, 17226, 330] then [167, 17226, 330]` (0 leaked images, meshes, or materials).

---

## 1440p Ultra Benchmarks (RTX 5080, City of Vera, `--bench 5`)

| Mode | Avg FPS | Median FPS | 1% Low | Worst ms | Input → Present | Warped Mouse |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| Standard / Native | 164 | 167 | 118 | 10.1 | 10.6 ms | — |
| Standard / DLSS | 181 | 185 | 126 | 8.5 | 10.4 ms | — |
| RT GI / Native | 136 | 140 | 97 | 11.8 | 11.8 ms | — |
| RT GI / DLSS | 161 | 166 | 117 | 10.1 | 11.0 ms | — |
| RT GI / DLSS+RR | 112 | 116 | 80 | 13.8 | 13.8 ms | — |
| RT GI / DLSS+RR+FG+FW (2× FG) | 143 | 132 | 127 | 8.2 | 13.4 ms | 0.15 ms |
| PathTraced / Native | 131 | 135 | 94 | 12.2 | 12.1 ms | — |
| PathTraced / DLSS | 156 | 161 | 110 | 9.8 | 11.2 ms | — |
| PathTraced / DLSS+RR | 106 | 109 | 74 | 14.5 | 14.4 ms | — |
| PathTraced / DLSS+RR+FG+FW (2× FG) | 132 | 123 | 117 | 8.8 | 14.5 ms | 0.15 ms |

---

## Visually Verified QA Screenshots (`build/qa_shots/`)

All 3 screenshots captured at `1920×1080` Ultra RT GI + DLSS-RR and inspected via `read_file`:
- `build/qa_shots/v11b_vera_dense_panorama.jpg` — High-altitude + canyon views confirming dense wall-to-wall white/cobalt towers, articulated monorail, Polaris Spire, Helios Apex Spire, red jump blocks, skylights, sky-gardens, Vera billboards, and 360° horizon.
- `build/qa_shots/v11b_foundry_interior.jpg` — Noise-free warm amber Foundry factory hall showing the soaring Reactor Core, daylight skylight sunbeam, both `4.2 m` spinning wind-tunnel fans, red Lever 0, elevated catwalks, crawl vents, and both armored Blast Gates.
- `build/qa_shots/v11b_reborn_tech_hud.jpg` — `SLIDE` state (`22.5 m/s` crimson Powerslide bar, `MOMENTUM 86%`), top-center `POWERSLIDE · AFTERBOOST [SPACE]` sweet-spot timing bar, crisp `PRK TECH` billboard reflection, and complete `REBORN KIT` Showroom.
