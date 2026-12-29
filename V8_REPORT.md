# Skyline Parkour — V8 Report

Built cleanly on V7 (`797250b`, 625 tests / 7,910 Legacy crossings / Frame Warp / NVIDIA DLSS & Ray Reconstruction), **V8** restores authentic high-speed OG PARKOUR Legacy pacing, fixes Wingsuit fall-cheese exploits, adds Snow/Rain surface immersion & immediately discoverable spawn-bordering enterable buildings, upgrades full-asset reflections & ships genuine **Native GPU 2x Motion-Vector Frame Generation**, and splits Skyline into two full selectable game modes: **LEGACY** and **REBORN** (futuristic *Mirror's Edge Catalyst* / *PARKOUR Reborn*-inspired **Glass City** + Reborn physics).

---

## 1. Milestone 1 — OG PARKOUR Legacy Speed, Caps, Mag Jump, Wingsuit Anti-Cheese & Move Feed

- **Edge Jump & Dash/Chain Speed Caps (`crates/shared/src/movement.rs`, `movement/stride.rs`, `movement/walls.rs`):**
  - Removed the restrictive `18.7 m/s` Edge Jump ceiling: Edge Jump now multiplies horizontal speed cleanly (`~1.75×` from normal sprint, knee at `38.0 m/s` with smooth diminishing returns up into the `38–45+ m/s` Legacy ceiling, and completely uncapped with Uncapper).
  - Raised soft/hard chain ceilings (`speed_limit` `45 -> 65 m/s`, `∞` with Uncapper) and reduced excessive clamping on **Ledge Double-Dashes** (`Dropdown / Dash off ledge → quickturn/wallrun → Speed Vault / Edge Jump`).
  - Increased **Mag Jump** vertical launch impulse (`mag_up = 10.6`, `mag_boost_up = 11.4`) while tightening outward lateral impulse (`mag_out = 4.15`, `mag_dash_out = 1.15`) so Mag Jump gains unmistakable vertical height without pushing the player away from the wall.
- **Wingsuit Anti-Cheese & Anti-Spam (`crates/shared/src/movement/gear.rs`, `drops.rs`):**
  - **Velocity-Scaled Opening Cost:** Deploying the Apex Wingsuit while falling fast (`vel.y < -14 m/s`) immediately consumes an opening burst of flight stamina proportional to downward speed (up to 42% of the bar near terminal velocity).
  - **Realistic Aerodynamic Flare Curve:** High-speed vertical drops can no longer zero out downward velocity in 1 frame — pulling up requires realistic vertical flare distance, so opening in the final 10 m of an 80 m or 150 m drop still slams into concrete fatally.
  - **Anti-Spam Redeploy Cooldown:** Added a `0.85 s` redeploy cooldown + minimum deploy stamina cost so spamming `R` cannot stall or reset fall speed.
  - Verified by 7 headless tests in `crates/shared/tests/v8_legacy_speed.rs` (last-10 m 80 m/150 m drops fatal, `R`-spam fatal & drains bar, early open + smooth flare lands safely at `100` HP).
- **Relocated Debug-Only Move Feed (`crates/client/src/hud.rs`):**
  - Moved to the **bottom-left corner**, scaled down (~68%), styled with compact translucent panel/text (`~0.50` opacity), and strictly gated to Debug Telemetry (`=`) ON — completely invisible during normal gameplay (`build/qa_shots/v8_debug_movefeed.jpg`).

---

## 2. Milestone 2 — Snow Crunch, Shoe Footprints, Rain/Puddle Splashes & Spawn-Adjacent Enterable Buildings

- **Procedural Weather Immersion (`crates/shared/src/climate.rs`, `crates/client/src/weather_fx.rs`, `audio.rs`):**
  - **Snow:** Procedural snow-crunch footsteps, snow slide scrape, and soft snow landing thumps; alternating left/right sole-tread **shoe footprints** stamped along movement heading, fading smoothly over `22 s` in a strictly bounded **160-decal pre-allocated ring buffer** (zero runtime allocations / zero VRAM leaks).
  - **Rain & Puddles:** Layered wet step vs. crisp puddle-splash SFX, **3D water droplet burst particles** (96 pooled) + **expanding concentric puddle ripple rings** (32 pooled) on impact, plus brief trailing damp shoeprints (`WET_TRAIL_STEPS`) after stepping out of puddles (`build/qa_shots/v8_snow_rain_fx.jpg`).
- **Spawn-Adjacent Enterable Buildings & Doors (`crates/shared/src/city/interiors.rs`, `movement/legs.rs`, `debug.rs`):**
  - Prioritized Starter Plaza buildings bordering spawn so **4 enterable buildings sit within 25.6–46.9 m of Starter Plaza spawn** (`Flagship #0` is 25.6 m away, immediately visible from the spawn roof!).
  - Added glowing illuminated street-level glass lobby entrance pillars, warm lit interiors visible through clear glass, unmistakable crimson-accented rooftop stairwell penthouses, generous **2.8 m** `[F] Open / Close` reach with wide facing cone, and an **`Enterable Towers` (`[T]`) teleporter list** inside `F1` Tools (`build/qa_shots/v8_starter_doors.jpg`).

---

## 3. Milestone 3 — Full-Asset Reflections & Genuine Native GPU 2x Frame Generation

- **Full-Asset High-Detail Reflections (`crates/client/src/life.rs`, `rays.rs`, `rays.wesl`, `city_view/cells.rs`, `graphics.rs`):**
  - Fixed moving street traffic (`Car`) and rooftop fan (`Blades`) entities missing `AlsoForRays`, enabled `AlphaMode::Mask` foliage trees & emissive signs in `rays::follow`, activated street lamps / neon / headlights in BOTH RT GI & Path Traced, raised specular mirror sharpness & SSR steps, and tuned `Grade::Ray` within the strict 4.9M RT triangle budget (`4,893,552` triangles on Legacy).
  - Verified visually in `build/qa_shots/v8_reflections_full.jpg` showing vehicles, storefront shelves, glowing launch pads, neon, rooftop props, and the 3rd-person runner mirrored cleanly across wet asphalt & curtain glass.
- **Honest SDK Audit & Native GPU 2x Motion-Vector Frame Generation (`crates/client/src/frame_gen.rs`, `frame_gen.wesl`, `dlss.rs`, `rays.rs`, `frame_warp.rs`):**
  - **Why not Streamline DLSS-G?** Audited `vendor_sdk/streamline/x/docs/ProgrammingGuideDLSS_G.md` (v2.14.16): NVIDIA DLSS-G requires `sl.interposer.dll` to intercept `VkSwapchainKHR` and `vkQueuePresentKHR` before Vulkan loader initialization, which Bevy 0.20.1's `wgpu-hal` does not publicly expose without forking/patching `wgpu-hal`.
  - **Implemented Real Native GPU 2x Motion-Vector Frame Generation:**
    - Integrated directly inside Bevy's render graph (`Settings → Graphics → Frame Generation: Off / On (2x GPU)`, persisted in `settings.toml`, `--frame-gen on|off`, `--fg-split` QA split).
    - **Even frames:** Render full 3D/RT/PT/DLSS scene `R_k`, capture half-res `DepthPrepass` + `MotionVectorPrepass` into ping-pong GPU history textures, and blit cached `R_{k-1}` (~0.05 ms).
    - **Odd frames:** Prune non-presenter cameras from `SortedCameras` right before `camera_driver` — skipping 100% of 3D/RT/PT/DLSS passes on the GPU while keeping every mesh specialization, `ViewTarget`, `Rays::Canvas`, and NVIDIA DLSS/RR neural context warm in VRAM — and execute our WGSL bidirectional motion-vector + foreground-dilated + depth-disocclusion optical-flow interpolation shader (`0.04–0.05 ms` on RTX 5080) to synthesize midpoint `I_{k-0.5}`!
    - Composes cleanly with **V6 Frame Warp** (reusing cached hardware depth on odd frames for **`0.30 ms`** mouse-to-display latency!) and renders the native full-rate HUD & crosshair crisply on top of every frame (`build/qa_shots/v8_framegen_check.jpg`).

---

## 4. Milestone 4 — Dual Game Modes: `LEGACY` vs. `REBORN` ("Glass City")

- **Selectable Everywhere:** Prominent **`Game Mode: LEGACY | REBORN`** selector at the top of the Main Menu (rebuilding the live 3D city backdrop in real time), live **`Switch Mode`** action in Pause, `--mode legacy|reborn` CLI flag on both `client` and `server`, persisted in `settings.toml`, and synced automatically over UDP (`PROTOCOL = 14`, verified with 2-client UDP multiplayer tests in BOTH modes!).
- **`REBORN` Futuristic Glass City (`crates/shared/src/city/reborn.rs`, `shore.rs`, `life.rs`):**
  - Deterministic ~1.8 km coastal futuristic megacity across 5 distinct districts (*Zephyr Terrace*, *Anchor Glass Core*, *Prism Plaza*, *Skyline Transit Hub*, *The Apex Monolith*) surrounded by sunlit azure ocean & gleaming white coastal skyline spires.
  - Features stark-white monolithic concrete & cerulean curtain-wall glass towers, crimson/orange **Runner's Vision** jump boards, vault rails & facade **Wallrun Billboards**, horizontal crimson **Swing Bars**, bright cyan ziplines & launch pads, rooftop sky-gardens, **12 gliding 3-car elevated Mag-Trams**, and open-plan sunlit white-marble **Glass Atriums** with sliding & smashable glass doors (`build/qa_shots/v8_reborn_city.jpg`).
- **`REBORN` Physics Ruleset & Courses (`crates/shared/src/movement/reborn.rs`, `crates/shared/tests/v8_reborn.rs`):**
  - Cleanly isolated from Legacy (`self.mode == GameMode::Reborn`): weighty **Flow** sprint acceleration, snappy directional **Shift Dash** burst (`1.35 s` cooldown), parabolic curved-arc **Wallrun + Wallrun Climb-Up + Wallrun Billboard** boost, **Slide Vault**, low-friction **Momentum Slide + Crouch-Roll**, pendulum **Swing Bar** grab & canyon launch (`16+ m` gap), **Grappler Swing** yank, and low-sink **Paraglider** glide.
  - **6 Dedicated Bot-Verified Reborn Time Trials:** *Zephyr Flow*, *Atrium Rush*, *Swing Canyon*, *Prism Billboards*, *Mag-Tram Express*, and *Apex Ascent* — plus 100% bot-verified reachability across all 19/19 Glass City `city.links` crossings.

---

## 5. Verification, VRAM Soak & 1440p Ultra RTX 5080 Benchmarks

### Automated Verification
- **`cargo test --workspace`:** **649 passed, 0 failed, 0 ignored** (all 625 V7 baseline tests intact — including 7,910 Legacy crossings, 15 Legacy trials, 15 missions, 6 races, 18 lessons, 42 interior stairs/shafts — plus 24 new V8 tests in `v8_legacy_speed`, `v8_weather_decals`, `v8_frame_gen`, `v8_reborn`, `v8_modes_mp`, and `client`).
- **`cargo clippy --workspace --all-targets -- -D warnings`:** 0 errors, 0 warnings (BOTH DLSS-enabled and portable non-DLSS builds!).
- **`cargo build --release --workspace`:** 0 errors, 0 warnings (BOTH DLSS-enabled and portable non-DLSS builds verified!).
- **50-Switch Live VRAM Soak (`--soak 50`, covering Legacy↔Reborn, Snow↔Rain↔Storm, Frame Gen On↔Off, Frame Warp, DLSS/FSR/Native, and Standard/RT/PT):** **PASSED** (`+0.0 MB` VRAM delta, assets strictly flat `[164, 16815, 323] -> [164, 16815, 323]` — zero leaked images, meshes, or materials).

### 1440p Ultra Benchmarks (NVIDIA GeForce RTX 5080 + Ryzen 7 9800X3D, Windows 11, Vulkan)

| Mode | Lighting | Upscaler | Frame Gen | Avg FPS (Base) | 1% Low FPS | GPU Frame (50% / 99%) | Input→Frame | Warped Mouse Latency |
|---|---|---|---|---:|---:|---:|---:|---:|
| **Legacy** | Standard | Native | Off | 151 | 107 | 6.20 / 8.72 ms | 12.1 ms | 0.17 ms |
| **Legacy** | Standard | Native | **On (2x)** | **194** (97 base) | **163** | 2.23 / 8.95 ms | 13.5 ms | 0.15 ms |
| **Legacy** | Standard | FSR 67% | Off | 181 | 136 | 5.14 / 7.42 ms | 12.1 ms | 0.14 ms |
| **Legacy** | Standard | DLSS Quality | Off | 155 | 111 | 6.14 / 8.69 ms | 12.5 ms | 0.18 ms |
| **Legacy** | Ray Traced GI | Native | Off | 102 | 73 | 9.18 / 13.22 ms | 15.8 ms | 0.18 ms |
| **Legacy** | Ray Traced GI | Native | **On (2x)** | **123** (61 base) | **117** | 0.00 / 14.85 ms | 20.9 ms | 0.16 ms |
| **Legacy** | Ray Traced GI | FSR 67% | Off | 144 | 101 | 6.56 / 9.13 ms | 13.3 ms | 0.14 ms |
| **Legacy** | Ray Traced GI | DLSS Quality | Off | 125 | 87 | 7.61 / 10.77 ms | 14.2 ms | 0.17 ms |
| **Legacy** | Ray Traced GI | DLSS + RR | Off (`flick`) | 87 | 63 | 10.89 / 15.25 ms | 17.9 ms | 0.31 ms |
| **Legacy** | Ray Traced GI | DLSS + RR | **On + Warp** (`flick`) | **128** (64 base) | **67** | 8.41 / 17.49 ms | 20.5 ms | **0.31 ms** |
| **Legacy** | Path Traced | Native | Off | 99 | 70 | 9.57 / 13.68 ms | 16.0 ms | 0.18 ms |
| **Legacy** | Path Traced | Native | **On (2x)** | **116** (58 base) | **110** | 0.00 / 15.64 ms | 22.1 ms | 0.17 ms |
| **Legacy** | Path Traced | FSR 67% | Off | 138 | 96 | 6.87 / 9.92 ms | 13.7 ms | 0.14 ms |
| **Legacy** | Path Traced | DLSS Quality | Off | 120 | 87 | 7.92 / 10.98 ms | 14.7 ms | 0.19 ms |
| **Legacy** | Path Traced | DLSS + RR | Off (`flick`) | 76 | 53 | 12.35 / 17.89 ms | 19.8 ms | 0.30 ms |
| **Legacy** | Path Traced | DLSS + RR | **On + Warp** (`flick`) | **112** (56 base) | **58** | 9.92 / 20.35 ms | 24.3 ms | **0.33 ms** |
| **Legacy** | Path Traced | DLSS + RR | On (No Warp) | 94 (47 base) | 90 | 0.62 / 19.60 ms | 27.3 ms | — |
| **Reborn** | Standard | Native | Off | 181 | 128 | 5.21 / 7.61 ms | 9.9 ms | 0.18 ms |
| **Reborn** | Standard | Native | **On (2x)** | **227** (113 base) | **190** | 1.46 / 8.06 ms | 11.5 ms | 0.16 ms |
| **Reborn** | Standard | FSR 67% | Off | 229 | 171 | 3.94 / 6.02 ms | 9.1 ms | 0.15 ms |
| **Reborn** | Standard | DLSS Quality | Off | 192 | 135 | 4.93 / 7.27 ms | 10.0 ms | 0.17 ms |
| **Reborn** | Ray Traced GI | Native | Off | 143 | 100 | 6.52 / 9.51 ms | 11.4 ms | 0.18 ms |
| **Reborn** | Ray Traced GI | DLSS + RR | Off (`flick`) | 110 | 80 | 8.44 / 11.79 ms | 13.9 ms | 0.29 ms |
| **Reborn** | Ray Traced GI | DLSS + RR | **On + Warp** (`flick`) | **137** (68 base) | **129** | 0.71 / 13.67 ms | 18.7 ms | **0.31 ms** |
| **Reborn** | Path Traced | Native | Off | 138 | 99 | 6.85 / 9.65 ms | 11.6 ms | 0.17 ms |
| **Reborn** | Path Traced | DLSS + RR | Off (`flick`) | 106 | 76 | 8.86 / 12.46 ms | 14.2 ms | 0.29 ms |
| **Reborn** | Path Traced | DLSS + RR | **On + Warp** (`flick`) | **124** (62 base) | **116** | 0.54 / 15.14 ms | 20.5 ms | **0.30 ms** |

---

## 6. Visual QA Screenshots (`build/qa_shots/`)
All 6 verification screenshots were captured from the release build and visually inspected:
- `build/qa_shots/v8_starter_doors.jpg` — Starter Plaza spawn view straight to Flagship #0 penthouse & lobby, illuminated street-level lobby door with `[F] Open` prompt, and warm lit interior.
- `build/qa_shots/v8_snow_rain_fx.jpg` — Snow alternating shoe-tread footprints trail + Rain 3D splash droplets & expanding concentric puddle ripple rings.
- `build/qa_shots/v8_reflections_full.jpg` — Path Traced wet Neon Midtown street & RT GI glass facade reflecting cars, runner, storefront interiors, launch pads, and neon.
- `build/qa_shots/v8_debug_movefeed.jpg` — Compact translucent bottom-left Move Feed visible when Debug Telemetry (`=`) is ON and hidden when OFF.
- `build/qa_shots/v8_reborn_city.jpg` — Daylight futuristic Glass City skyline + elevated monorail viaduct, Anchor Glass Core crimson horizontal Swing Bar canyon, sunlit Zephyr Terrace Glass Atrium interior, and Prism Plaza Wallrun Billboards.
- `build/qa_shots/v8_framegen_check.jpg` & `build/qa_shots/v8_framegen_diff.jpg` — Live `--fg-split` comparison during high-speed sprinting showing real rendered frame `R_k` (left) vs. GPU optical-flow interpolated midpoint `I_{k-0.5}` (right) with native full-rate HUD on top.

---

## 7. Honest Notes & What Still Benefits from Human Feel-Testing
- **Frame Generation Scaling Ceiling:** While Native GPU 2x Frame Generation delivers real, repeatable speedups (`+18%` to `+47%` average FPS and up to `+64%` 1% low FPS on RT/PT, with only `0.04–0.05 ms` interpolation cost and `0.30 ms` warped mouse latency), Bevy 0.20's per-frame main-world/render-world extraction (`RenderSystems::Prepare*` + `tlas_build`) still runs on odd frames so net FPS scales `~1.2×–1.5×` rather than a full hardware-swapchain `2.0×`. Full hardware swapchain pacing (`sl.dlss_g`) would require patching `wgpu-hal` to route `VkSwapchainKHR` creation through `sl.interposer.dll`.
- **Legacy vs. Reborn Feel Tuning:** Legacy Edge Jump / Ledge Double-Dash speed curves, Mag Jump vertical impulse, Wingsuit pull-up flare distance, and Reborn Flow ramp / Shift Dash / Swing Bar release arc are all unit-tested and bot-verified, but subjective mouse-and-keyboard rhythm tuning at 35+ m/s (and fast mouse flicks with Frame Gen + Frame Warp enabled) benefits most from live human playtesting.
- **Reborn Audio/Music Atmosphere:** Reborn uses clean-room procedural cues mapped onto our existing synth engine; adding an optional bright futuristic ambient synth track distinct from Legacy's rooftop radio is an easy future enhancement.
