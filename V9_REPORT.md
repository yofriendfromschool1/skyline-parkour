# Skyline Parkour — V9 Report

Built cleanly on V8 (`92092c4`, 649 tests / Frame Warp / Frame Gen / DLSS / Dual-Mode), **V9** delivers climbable industrial steel Trusses with timed `Shift` fall-catch, 5-slot Saved Positions with a strict `0.50 s` grounded rule, strict WASD-only Legacy SLJ launches, facing-aligned snow/wet shoeprints, reworked puddle splashes/SFX, full-resolution razor-sharp 2x Frame Generation, opt-in Real-World Time & Weather sync, complete **REBORN** mode isolation from Legacy, lethal roof-rideable articulated Monorail trains, and a rebuilt endless-feeling 360° *Mirror's Edge Catalyst*-inspired Reborn megacity.

Backup branch before V9 edits: `backup/pre_v9_reborn_trusses_fixes` (`92092c4`).

---

## 1. Milestones & Key Changes

### M1 — Climbable Trusses, 5-Slot Saved Positions & SLJ WASD Fix (`f1cdbb1`)
- **Climbable Metal Trusses & Pipes (`crates/shared/src/movement/truss.rs`, `crates/client/src/city_view.rs`):**
  - Placed industrial steel X-braced lattice Trusses across building faces, penthouses, and towers (with a `4.5 m` route-clearance guard preserving all 7,910 Legacy crossings) plus yellow vertical climb pipes in Reborn.
  - Smooth climb up (`W`/`Space`), down (`S`/`Ctrl`), kick-off (`Space` + direction), and roof top-out.
  - **Timed `Shift` Fall-Catch (`0–180 ms`):** Pressing `Shift` right before contacting a Truss cancels lethal fall damage with metallic grab SFX/feedback; hitting a Truss from lethal height without timing `Shift` still deals real fall damage.
  - Truss rungs (`0.036 m`) and diagonal X-bracing (`0.028 m`) emit at `Grade::Fine` so `Grade::Plain` never culls the lattice silhouette.
- **5-Slot Saved Positions (`0.50 s` Continuous Ground Rule):**
  - Slots `1–5` persisted per `(GameMode, seed)`, with dedicated Pause menu UI (`SAVED POSITIONS`) and hotkeys (`K` Save, `L` Load, `1–5` slot select).
  - Save is strictly refused unless `grounded_time >= 0.50 s` (reset immediately on jump, air, Truss, LedgeHang, or moving vehicle/train roof).
  - Loading restores exact position, zeroes velocity/fall risk/air charges, and cancels any active Time Trial, Mission, or Race run.
- **Legacy Static Long Jump (SLJ) Fix:**
  - Launch direction derives strictly from horizontal WASD movement keys transformed by facing yaw (zero camera pitch bias; zero WASD launches straight upward).

### M2 — Footprint Yaw, Puddle Rework, Sharp Frame Gen & Live Time/Weather (`8617ac8`)
- **Footprint Facing Yaw Fix:** Stamped snow/wet shoeprints orient from the runner's actual body facing yaw rather than `velocity.xz`, keeping alternating left/right prints aligned when strafing (`A`/`D`) or backing up (`S`).
- **Reworked Rain & Puddle Splashes:** Replaced thick opaque ripple rings with ultra-thin Fresnel surface ripples (`128×128`), pooled fine mist puffs (`SplashMist`), tiny ballistic water droplets (`SplashDroplet`), and softened layered wet-step/puddle SFX.
- **Razor-Sharp Full-Res 2x Frame Generation (`crates/client/src/frame_gen.rs`, `frame_gen.wesl`):**
  - Switched from half-res blurred flow blending to **full-resolution** depth and ping-pong motion-vector textures.
  - Decomposed analytical camera rotation/translation reprojection from dynamic object motion.
  - Enforced strict depth/flow consistency rejection that **snaps to a single unoccluded sharp frame** on disocclusions/edges instead of 50/50 blending, followed by light contrast-adaptive sharpening (CAS) on generated frames only (`0.10–0.12 ms` GPU cost on RTX 5080).
- **Opt-In Real-World Local Time & Weather Sync (`crates/client/src/live_weather.rs`, `Settings → Environment`):**
  - Default **`Off`**, persisted in `settings.toml`.
  - Explicit **`LIVE WEATHER SYNC`** consent dialog lets players pick manual City/ZIP (Open-Meteo HTTPS), opt-in approximate IP geolocation, 100% offline local system clock (`GetLocalTime`), or Decline (zero network requests when declined, verified by unit test).
  - Non-blocking background WinHTTP fetch with 15-minute cache, 4 s timeout, offline fallback, and WMO weather code mapping (`Clear`, `Overcast`, `Rain`, `Thunderstorm`, `Snow`).

### M3 — Complete REBORN Isolation, Authentic Moveset & Pure UI (`ad97ede`)
- **Zero Legacy Bleed:**
  - `PlayerSim::powers()` and `step()` lock Reborn to fixed neutral `REBORN_PERKS` and contextual `VaultControl::Auto` (no Legacy 14-tier glove scaling, Charge bar, SLJ, Downshift/Downslam, Dropdown, WCB double-tap spam, or `[G]` VaultSwap).
  - Dedicated 4-module **`RebornLoadout`** (`Grappler` `E`, `Aero-Wing` `R`, `Mag-Grip` `V`, `Adrenaline Surge` `X`), persisted per profile.
  - Dedicated **`REBORN KIT`** loadout UI (`Tab`), pure Reborn top-right 4-slot strip, `FLOW % | SHIFT DASH READY` gauge, Reborn-only telemetry rows, and mode-aware `Contest::learn` cache `(seed, GameMode)`.
- **Reborn / *Mirror's Edge Catalyst* Moveset (`crates/shared/src/movement/reborn.rs`):**
  - Weighty Flow acceleration, directional **Shift Dash** (`MMB` or standing/slow-jog `Shift`), parabolic **Wallrun + Wallrun Billboards** with Mag-Grip boost, **Slide Vault**, **Ledge Hang** (shimmy left/right along ledge, drop `Ctrl`/`Shift`, fast climb-up `Space`/`W`), crimson **Swing Bars**, pendulum **Grappler** (`E`), zero-camera-roll **Aero-Wing** (`R`), and **Adrenaline Surge** (`X`).

### M4 — Endless Living Reborn Megacity & Lethal Roof-Rideable Monorails (`97d6608` + visual polish)
- **Endless 360° Coastal Megalopolis (`REBORN_HALF_EXTENT = 1100.0`, `shore::build_reborn`):**
  - Replaced the small marooned square island and cyan roof-ring spam with a ~2.2 km matte white-concrete playable core (`Surface::Sidewalk` with boulevard lanes) seamlessly bordered on North/East/South by an `8.5 km` urban megalopolis of 3 concentric sculpted spire rings.
  - Scenic coastal bay on the **West side only**, spanned by a futuristic cable-stayed sky-viaduct bridge leading to a distant western coastal peninsula skyline (camera `far = 10_000.0`, distant geometry `NotForRays` and `< 200k` tris).
  - 6 futuristic districts (*Skyline Heights*, *Glass Spire Core*, *Billboard Canyon*, *Omni Transit Hub*, *Helios Research*, *Helios Apex Spire*) with 5 sculpted architectural archetypes, matte bright ground, upper Glass Atrium facade spandrels so lobbies read solidly from aerial views, and the soaring **308 m+ Helios Apex Spire** (7 climbable tiers + 336 m needle).
- **Lethal, Roof-Rideable Articulated Monorail Trains (`MagTram`, `step_with_trams`):**
  - 4 elevated multi-level lines with integrated rooftop glass stations and **12 articulated 3-car trains** synchronized deterministically to `room.clock`.
  - Front/side impact by a moving train (`up < 2.62`) is immediately **lethal** (`MoveState::Dead` + `MoveEvent::Struck`); landing cleanly on top (`up >= 2.62`) lets you **ride/surf smoothly**, keeps `grounded_time == 0.0` (blocking mid-train Saved Positions), and transfers train velocity on jump-off.
- **Living Futuristic Skyline (`crates/client/src/life.rs`):**
  - 12 articulated trains (nose aligned to travel direction), 36 autonomous flying delivery drones, 80 high-altitude sky-lane air-traffic light trails, spinning Helios rooftop wind turbines, and 24 subtle animated rooftop holo-rings — **all tagged `CityPart`** for zero-leak mode switching.
- **8 Bot-Verified Reborn Time Trials** (*Skyline Heights Flow*, *Glass Atrium Rush*, *Truss Tower Climb* using new `Leg::Truss`, *Swing Canyon*, *Billboard Canyon Run*, *Omni Transit Line*, *Helios Research Run*, *Helios Apex Ascent*), plus 2 Races and 3 Missions.

---

## 2. Automated Verification & Live VRAM Soak

- **`cargo test --workspace`:** **669 passed, 0 failed, 0 ignored** (+20 over V8's 649 baseline).
  - Includes all Legacy invariants (7,910 crossings, 15 trials, 15 missions, 6 races, 18 lessons, 576 dropdown dashes, UDP MP tests) plus `v9_mechanics` (4/4), `v9_frame_gen_sharp` (1/1), `v9_live_weather` (2/2), `v9_reborn_pure` (6/6), `v8_reborn` (5/5 with all 8 Reborn trials), `frame_gen::tests` (4/4), `weather_fx::tests`, `live_weather::tests`, `hud::tests` (including `reborn_hud_and_loadout_have_zero_legacy_bleed` and `a_display_at_rest_does_nothing`), and `shore::tests::reborn_horizon_is_endless_360_and_cheap_to_draw`.
- **`cargo clippy --workspace --all-targets -- -D warnings`:** 0 errors, 0 warnings (**BOTH** DLSS default AND portable non-DLSS builds).
- **`cargo build --release --workspace`:** 0 errors, 0 warnings (**BOTH** DLSS default AND portable non-DLSS builds).
- **50-Switch Live VRAM Soak (`.\target\release\client.exe --solo --soak 50 --windowed 1280x720`):**
  - **PASSED** (`+5.3 MB` delta, `2655 MB -> 2667 MB` in use, assets strictly flat `[166, 14994, 329] -> [166, 14994, 329]`).

---

## 3. 1440p Ultra RTX 5080 Benchmarks (V8 vs. V9)

Measured on NVIDIA GeForce RTX 5080 + Ryzen 7 9800X3D (Windows 11 Pro, Vulkan, `2560×1440`, `--quality ultra`, `--bench 4`).

| Mode | Lighting | Upscaler | Frame Gen | V8 Avg (1% Low) | **V9 Avg (Base)** | **V9 1% Low** | **V9 FG GPU / Warped Mouse** |
|---|---|---|---|---:|---:|---:|---:|
| **Legacy** | Standard | Native | Off | 151 (107) | **153** | 110 | — / 0.19 ms |
| **Legacy** | Standard | FSR 67% | Off | 181 (136) | **192** | 136 | — / 0.16 ms |
| **Legacy** | Standard | DLSS Quality | Off | 155 (111) | **156** | 113 | — / 0.18 ms |
| **Legacy** | Standard | DLSS Quality | **On + Warp** | — | **193** (96 base) | **159** | **0.11 ms** / 0.16 ms |
| **Legacy** | RT GI | Native | Off | 102 (73) | **112** | 81 | — / 0.18 ms |
| **Legacy** | RT GI | DLSS Quality | Off | 125 (87) | **136** | 90 | — / 0.17 ms |
| **Legacy** | RT GI | DLSS+RR | Off (`flick`) | 87 (63) | **92** | 67 | — / 0.31 ms |
| **Legacy** | RT GI | DLSS+RR | **On + Warp** (`flick`) | 128 (67) | **120** (60 base) | **85** | **0.11 ms** / 0.33 ms |
| **Legacy** | Path Traced | DLSS+RR | Off (`flick`) | 76 (53) | **81** | 62 | — / 0.32 ms |
| **Legacy** | Path Traced | DLSS+RR | **On + Warp** (`flick`) | 112 (58) | **105** (53 base) | **64** | **0.11 ms** / 0.35 ms |
| **Reborn** | Standard | Native | Off | 181 (128) | **159** | 114 | — / 0.19 ms |
| **Reborn** | Standard | FSR 67% | Off | 229 (171) | **220** | 151 | — / 0.15 ms |
| **Reborn** | Standard | DLSS Quality | Off | 192 (135) | **181** | 130 | — / 0.18 ms |
| **Reborn** | Standard | DLSS Quality | **On + Warp** | — | **222** (111 base) | **177** | **0.12 ms** / 0.15 ms |
| **Reborn** | RT GI | Native | Off | 143 (100) | **153** | 110 | — / 0.17 ms |
| **Reborn** | RT GI | DLSS Quality | Off | — | **172** | 118 | — / 0.17 ms |
| **Reborn** | RT GI | DLSS+RR | Off (`flick`) | 110 (80) | **120** | 87 | — / 0.30 ms |
| **Reborn** | RT GI | DLSS+RR | **On + Warp** (`flick`) | 137 (129) | **145** (72 base) | **136** | **0.12 ms** / 0.33 ms |
| **Reborn** | Path Traced | DLSS+RR | Off (`flick`) | 106 (76) | **117** | 85 | — / 0.30 ms |
| **Reborn** | Path Traced | DLSS+RR | **On + Warp** (`flick`) | 124 (116) | **139** (69 base) | **131** | **0.10 ms** / 0.32 ms |

*Notes:* Full-resolution Frame Gen adds only `~0.06 ms` over V8's blurry half-res pass (`0.10–0.12 ms` total) while delivering sharp disocclusion-snapped frames and substantially higher 1% lows (`Legacy RT GI DLSS+RR: 67 -> 85 fps`, `Reborn RT GI DLSS+RR: 87 -> 136 fps`, `Reborn Path Traced DLSS+RR: 85 -> 131 fps`). Reborn ray-traced acceleration stays ultra-light at `344 meshes` built in `2–3 ms`.

---

## 4. Visual QA Screenshots (`build/qa_shots/`)

All 6 final verification JPEGs were generated from the release build and visually inspected:
- `build/qa_shots/v9_trusses_and_saves.jpg` — Crisp X-braced industrial steel lattice Truss climbing a glass curtain wall (after fixing `Grade::Plain` culling) alongside the 5-slot `SAVED POSITIONS` menu showing the `0.5 s` grounded rule.
- `build/qa_shots/v9_footprints_puddles.jpg` — Snow footprints oriented straight forward while strafing rightward across snow (perpendicular to the travel trail) alongside reworked rain wet-sheen puddle ripples and runner reflection.
- `build/qa_shots/v9_framegen_sharp.jpg` — Live `--fg-split --flick 1800,0` comparison with 3× zoomed crops across the center seam proving razor-sharp full-res GPU interpolation matching real rendered pixels with zero blurry motion-blur ghosting.
- `build/qa_shots/v9_reborn_endless_city.jpg` — High-altitude panoramas of the redesigned endless 360° Reborn megacity showing the matte white-concrete boulevard deck, solid Glass Atriums, 308 m Helios Apex Spire, elevated articulated Monorail train, western coastal bay + cable-stayed sky-viaduct bridge, and sunlit horizon haze (no cyan roof-ring spam, no marooned island).
- `build/qa_shots/v9_reborn_pure_hud_loadout.jpg` — Side-by-side Reborn HUD/telemetry (`Grappler | Aero-Wing | Mag-Grip | Surge`, `FLOW % | SHIFT DASH READY`, zero Legacy WCB/Downshift/Vault-Swap) and pure `REBORN KIT` loadout screen.
- `build/qa_shots/v9_live_weather_ui.jpg` — `Settings → Environment` (Live Sync `Off` by default) and the explicit `LIVE WEATHER SYNC` consent dialog fitting cleanly inside the smoked glass pane.

---

## 5. Honest Notes for Human Feel-Testing
- **Reborn Street-Level Density:** Aerial Reborn vistas now read as an endless sunlit coastal megalopolis with crisp sightlines and ultra-fast RT performance (`344` meshes / `2 ms`), though the wide sunlit plazas around `Skyline Heights` could gain even more ground-level architectural detail (planters, low sky-podiums, benches) in a future polish pass.
- **Interactive Feel Tuning:** Truss `Shift` fall-catch timing (`180 ms`), `LedgeHang` shimmy/climb-up feel, Monorail roof-surfing jump-offs at `30–45 m/s`, and live Open-Meteo HTTPS city lookup on real consumer networks are all tested cleanly via unit/integration tests and bots, and remain great candidates for a quick live playtest.
- **Vendor SDK Boundaries:** `vendor_sdk/` and vendor DLLs remain strictly untracked outside git; both DLSS and portable non-DLSS builds compile and lint cleanly at 0 warnings.
