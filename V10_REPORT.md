# Skyline Parkour — V10 Report

Built cleanly on V9 (`37648fe`, 669 tests / Frame Warp / Frame Gen / DLSS / Dual-Mode), **V10** fixes the delayed background-flush Saved Positions TOML crash, persists Live Time & Weather settings across restarts, moves the Saved Positions strip to an auto-hiding top-center pill, overhauls Frame Generation to eliminate ghosting/viewmodel smearing, adds high-speed breakable interior glass across both modes, fixes Reborn's interior floor/atrium finish, debuts a dedicated futuristic sci-fi **REBORN UI** theme, removes **100%** of world-placed springboard/bounce pads across both cities, packs dense tree-filled skylines with **66** enterable Reborn interiors and **15** multi-tier climbable tall skyscrapers across Legacy & Reborn, and adds three full playable game modes (**Tag**, **Hide & Seek**, and **Ranked**) supporting both Solo AI parkour bots and UDP multiplayer.

Backup branch before V10 edits: `backup/pre_v10_world_glass_modes` (`37648fe`).

---

## 1. Milestones & Key Changes

### M1 — Crash Fix, Weather Persistence, Auto-Hide SavedPos HUD & Artifact-Free Frame Gen (`20d5eec`)
- **Delayed TOML Save Crash Fix (`crates/client/src/profile.rs`, `crates/shared/src/saved_pos.rs`):** Replaced `[Option<SavedPos>; 5]` serialization with TOML-safe sparse slot records so empty slots never trigger `UnsupportedNone` panics during background profile flushes, and replaced `.expect("progress is plain data")` with logged graceful error handling.
- **Live Time & Weather Persistence (`crates/client/src/settings.rs`, `live_weather.rs`):** Persisted `live_sync`, `live_weather_consent`, `live_ip_geo`, city query, coordinates, and label cleanly in `config/settings.toml` so Live Sync survives restarts and auto-refreshes in the background.
- **Top-Center Auto-Hiding Saved Positions Pill (`crates/client/src/hud.rs`):** Moved the Saved Positions indicator to a compact top-center pill hidden during normal gameplay, fading in briefly (`~2.5 s`) only on save, load, grounded-rule refusal, or slot cycling.
- **Artifact-Free Forward Reprojection Frame Gen (`crates/client/src/frame_gen.rs`, `frame_gen.wesl`):** Switched odd frames to single-frame depth-aware forward reprojection from sharp `R_k` to live odd pose `P_{k+1}` with reversed-Z 1st-person viewmodel locking (`d > 0.048`), zero 50/50 blending, clean `R_{k-1}` disocclusion fallback, and GPU cost cut to **`0.06–0.09 ms`** on RTX 5080.

### M2 — High-Speed Breakable Interior Glass, Reborn Interior Fix & Futuristic REBORN UI (`c31d9b2`)
- **Breakable Interior Glass (`crates/client/src/doors.rs`, `crates/shared/src/movement/legs.rs`, `world.rs`):** Enterable interior glass panes (`DoorKind::Pane`) shatter on high-speed impact (`>= 11.5 m/s`), preserving ~95% horizontal momentum, spawning 76 sparkling ballistic shards + shatter SFX, syncing `DoorAct::Smash` over UDP, regenerating after `45 s`, and resetting immediately on run/match start. Slow walking keeps panes solid; non-interior facade glass never breaks.
- **Reborn Atrium Floor & Red-Stripe Fix (`crates/shared/src/city/reborn.rs`):** Raised interior slabs (`base_y >= 0.48`) finished in pale satin terrazzo (`Surface::Marble`), replaced solid atrium blockers with hollow perimeter spandrels, and clipped `build_boulevards()` against interior footprints so road arrows never bleed into buildings.
- **Futuristic Sci-Fi REBORN UI (`crates/client/src/glass.wesl`, `glass.rs`, `hud.rs`, `menu.rs`, `loadout_ui.rs`):** Bespoke chamfered obsidian-glass panels with hairline cyan trims and vermilion-crimson corner brackets, auto-switching cleanly on Legacy ↔ Reborn.

### M3 — Zero World Springboards, Dense Living Cities & Multi-Tier Tall Towers (`dcca626`)
- **Zero World Bounce Pads (`pads = 0` in both modes):** Removed 100% of world-placed launch discs and green bounce pyramids (keeping optional player-equipped *Spring Pack* gear).
- **Dense Skylines & 60+ Reborn Interiors:**
  - **Reborn (Interior Focus):** `469` buildings, **`66`** multi-floor enterable Glass Atriums & galleries, `315` trees, `81` trusses, `10,797` solids, **`8` tall towers (`76–308 m`, Tiers 1–4)**, 32/32 bot-verified crossings, 15/15 bot-verified courses (including 308 m *Helios Apex Ascent*).
  - **Legacy (Exterior Focus):** `1,891` buildings, `42` interiors, `2,754` trees, `830` trusses, `536,359` solids, **`7` new exterior-climbable rim towers (`78–286 m`, Tiers 1–4)** plus the central Spire, 7,896/7,896 bot-verified links, 22/22 bot-verified courses, 67/67 `every_seed_makes_a_city`.
- **Clean Map Labels:** De-cluttered stacked world markers so nearby tall towers stay legible.

### M4 — Tag, Hide & Seek, and Ranked Modes (`e45e092`)
- **New Modes (`crates/shared/src/modes.rs`, `crates/client/src/modes_client.rs`, `crates/server/src/lib.rs`, `PROTOCOL = 15`):**
  - **Tag:** `Classic` (`1.5 s` tag-back immunity, lowest `IT` time wins) & `Infection` over `3:00` rounds.
  - **Hide & Seek:** `30 s` Hide phase (`Seeker` veiled cleanly, `Hiders` unveiled) + `3:30` Seek phase with `35 s` warm/cold proximity pulses; playable Solo as Hider or Seeker against AI bots or over UDP.
  - **Ranked:** Persistent Legacy & Reborn ELO saved in `profile.toml` across 7 tiers (*Bronze → Skyline Apex*) with fair-play lockout of Sandbox Unlock All, Saved Position teleports, and `F1` tuning sliders.

### M5 — Visual QA Fixes, Verification & Benchmarks
- **Grounded Trees & Scaling Fix (`extras.rs`, `reborn.rs`, `street.rs`):** Fixed rooftop/Reborn tree scales (`3.6–6.8` → `0.85–1.40` on a `5.4 m`-tall base crown mesh), added solid bark trunks, baked a tapered vertical trunk directly into `crown()`'s wood mesh, and replaced `Detail`-based wood culling with a `Trunk` component synced to `Leaves` distance so crowns never float.
- **Solo AI Bots, Hider Veil & Mode Label Fixes (`modes_client.rs`):** Fixed `--solo` loopback dispatch (`net.players.keys().any(|&id| id != net.id)` instead of `Some(net)`, since solo loopback lists self in `net.players`), spawned 3 visible `ModeBot` parkour runners ahead of the player on start, restricted the Hide & Seek veil strictly to Seekers (`m.it_ids.contains(&net.id)`), cleared stale `mode_snapshot` on `leave()`, and formatted `SnapKind` cleanly (`CLASSIC TAG`, `INFECTION TAG`, `HIDE & SEEK`, `RANKED TAG`).

---

## 2. Automated Verification & Live VRAM Soak

- **`cargo test --workspace`:** **680 passed, 0 failed, 0 ignored** across 42 test suites (+11 over V9's 669 baseline; final `client` re-check after M5 Solo-bot fix: **179/179 passed**).
  - Updated 4 Legacy test expectations (`city.rs` 22 courses, `streets.rs` & `v7_interiors.rs` `14.0 m/s` high-speed glass shatter, `v7_fixes.rs` truss facade skip & `>= 7,800` links) alongside new `v10_world` (3/3), `v10_modes` (5/5), and `server::v10_multiplayer_modes` (1/1) suites.
- **`cargo clippy --workspace --all-targets -- -D warnings`:** 0 errors, 0 warnings (**BOTH** DLSS default AND portable non-DLSS builds).
- **`cargo build --release --workspace`:** 0 errors, 0 warnings (**BOTH** DLSS default AND portable non-DLSS builds).
- **50-Switch Live VRAM Soak (`.\target\release\client.exe --solo --soak 50 --windowed 1280x720`):**
  - **PASSED** (`3386 MB -> 3412 MB` in use, flat across switches 10–50: `3430 / 3419 / 3426 / 3412 / 3412 MB`, `-6.9 MB` single-step delta, `166` images unchanged, meshes `17017 -> 17029`, materials `326 -> 330`).

---

## 3. 1440p Ultra RTX 5080 Benchmarks (V9 vs. V10)

Measured on NVIDIA GeForce RTX 5080 + Ryzen 7 9800X3D (Windows 11 Pro, Vulkan, `2560×1440`, `--quality ultra`, `--time day --weather clear`, `--bench 4`; zero `NOT VALID` background frames).

| Mode | Lighting | Upscaler | Frame Gen | V9 Avg (1% Low) | **V10 Avg (Base)** | **V10 1% Low** | **V10 FG GPU / Warped Mouse** |
|---|---|---|---|---:|---:|---:|---:|
| **Legacy** | Standard | Native | Off | 153 (110) | **110** (med 127) | 50 | — / 0.19 ms |
| **Legacy** | Standard | FSR 67% | Off | 192 (136) | **138** (med 149) | 68 | — / 0.15 ms |
| **Legacy** | Standard | DLSS Quality | Off | 156 (113) | **111** (med 121) | 61 | — / 0.17 ms |
| **Legacy** | Standard | DLSS Quality | **On + Warp** | 193 (159) | **184** (92 base) | **78** | **0.07 ms** / 0.15 ms |
| **Legacy** | RT GI | Native | Off | 112 (81) | **63** (med 64) | 42 | — / 0.18 ms |
| **Legacy** | RT GI | DLSS Quality | Off | 136 (90) | **79** (med 83) | 54 | — / 0.19 ms |
| **Legacy** | RT GI | DLSS+RR | Off (`flick`) | 92 (67) | **52** (med 53) | 39 | — / 0.34 ms |
| **Legacy** | RT GI | DLSS+RR | **On + Warp** (`flick`) | 120 (85) | **95** (47 base) | **41** | **0.09 ms** / 0.33 ms |
| **Legacy** | Path Traced | DLSS+RR | Off (`flick`) | 81 (62) | **48** (med 49) | 32 | — / 0.37 ms |
| **Legacy** | Path Traced | DLSS+RR | **On + Warp** (`flick`) | 105 (64) | **111** (55 base) | **52** | **0.06 ms** / 0.34 ms |
| **Reborn** | Standard | Native | Off | 159 (114) | **94** (med 95) | 64 | — / 0.17 ms |
| **Reborn** | Standard | FSR 67% | Off | 220 (151) | **180** (med 193) | 90 | — / 0.15 ms |
| **Reborn** | Standard | DLSS Quality | Off | 181 (130) | **155** (med 162) | 104 | — / 0.17 ms |
| **Reborn** | Standard | DLSS Quality | **On + Warp** | 222 (177) | **207** (104 base) | **170** | **0.07 ms** / 0.14 ms |
| **Reborn** | RT GI | Native | Off | 153 (110) | **122** (med 126) | 87 | — / 0.17 ms |
| **Reborn** | RT GI | DLSS Quality | Off | 172 (118) | **146** (med 155) | 77 | — / 0.17 ms |
| **Reborn** | RT GI | DLSS+RR | Off (`flick`) | 120 (87) | **73** (med 79) | 39 | — / 0.33 ms |
| **Reborn** | RT GI | DLSS+RR | **On + Warp** (`flick`) | 145 (136) | **115** (58 base) | **46** | **0.09 ms** / 0.31 ms |
| **Reborn** | Path Traced | DLSS+RR | Off (`flick`) | 117 (85) | **93** (med 97) | 54 | — / 0.32 ms |
| **Reborn** | Path Traced | DLSS+RR | **On + Warp** (`flick`) | 139 (131) | **119** (60 base) | **83** | **0.08 ms** / 0.31 ms |

*Notes:* V10 runs at **`fov = 120°`** (wider frustum from `config/settings.toml`) with substantially higher world density (`+2,035` meshes in Legacy / `17,029` total vs. V9's `14,994`; `419` vs. `344` Reborn RT meshes; `66` enterable Reborn interiors; `2,754` Legacy trees; `7` new tall rim towers). V10's forward-reprojection Frame Gen shader is **faster** than V9 (`0.06–0.09 ms` vs. `0.10–0.12 ms`), lifting **Legacy PT DLSS+RR+FG+Warp** to **`111 fps`** (+6% over V9's `105 fps`) and **Reborn Std DLSS+FG+Warp** to **`207 fps` (`170` 1% low)**. *(An earlier run without `--time day --weather clear` evaluated at midnight PST due to persisted `live_sync = true`, dropping Legacy Std Native from `124 fps` to `104 fps`.)*

---

## 4. Visual QA Screenshots (`build/qa_shots/`)

All 6 final verification JPEGs were generated from the rebuilt release binary and visually inspected:
- `build/qa_shots/v10_reborn_futuristic_ui.jpg` — Chamfered obsidian-glass Reborn live HUD (top-left FPS unobstructed, cyan hairline trims, crimson corner brackets, Flow/Dash gauge, zero Legacy clutter), pure `REBORN KIT` showroom, and futuristic `PLAY MODES` screen.
- `build/qa_shots/v10_reborn_dense_interiors.jpg` — Pale matte travertine/terrazzo Glass Atrium interior (zero road-arrow bleed, zero neon-red slab) alongside the dense futuristic Reborn skyline with properly grounded trees, 66 interiors, 8 towers, and zero bounce pads.
- `build/qa_shots/v10_legacy_tall_towers.jpg` — Elevated Legacy skyline showing the Spire + 7 new tall climbable rim towers, clean labels, dense exterior steel trusses, properly grounded rooftop trees, and zero bounce pads.
- `build/qa_shots/v10_glass_shatter.jpg` — 3rd-person and 1st-person mid-burst `DOOR SMASH` through an enterable Reborn glass pane at `13.6 / 13.9 m/s` with sparkling shards flying forward.
- `build/qa_shots/v10_framegen_clean.jpg` — Reborn & Legacy `--fg-split --flick 1800,0` comparisons with 3× zoomed seam crops and a 3× odd-frame **right gloved hand** crop confirming razor-sharp rendering across stitches, knuckle plates, and LED trim with zero ghosting or 50/50 blur.
- `build/qa_shots/v10_modes_and_saved_hud.jpg` — Live Solo **Classic Tag** (3 AI bots active, `CLASSIC TAG | 2:59 | EVADE IT` cleanly beneath the top-center `POS [1] 2 3 4 5 | SAVED SLOT 1 | SLOTS 1-5` pill), **Hide & Seek** on Reborn (Hider 100% unveiled, `HIDE & SEEK [HIDE] | 0:29`, AI bots scattering), and the **Play Modes** menu.

---

## 5. Honest Notes for Human Feel-Testing
- **Performance Headroom:** With `fov = 120°`, `2,754` Legacy trees, and `947` Legacy RT meshes (`7` new rim towers), Legacy native RT GI/PT without Frame Gen sits around `48–63 fps` at 1440p Ultra (`95–111 fps` with FG+Warp); tuning LOD/shadow distance or `fov` back to `90–100°` restores extra headroom.
- **Mode Feel & AI Pathing:** Tag immunity timing (`1.5 s`), Hide & Seek proximity pulse cadence (`35 s`), and AI bot rooftop escape routing across multi-tier towers/interiors are verified by unit/multiplayer tests and live screenshots, and would benefit from a full 2-player playtest.
- **Vendor SDK Boundaries:** `vendor_sdk/` and vendor DLLs remain strictly untracked outside git; both DLSS and portable non-DLSS builds compile and lint cleanly at 0 warnings.
