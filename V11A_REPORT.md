# V11a Report — Bug Fixes, 1:1 *PARKOUR Legacy* Parity & Floor Is Lava

**Baseline:** V10 (`ab6b42c`, preserved on `backup/pre_v11a_legacy_lava_fixes`)  
**Hardware:** Windows 11 Pro · Ryzen 7 9800X3D · NVIDIA GeForce RTX 5080 (Vulkan 1.4, driver 621.47)  
**Clean-Room:** 100% original procedural meshes, PBR textures, shaders, brands/billboards, and SFX. Zero `vendor_sdk/` or DLL files tracked in git.

---

## Milestone 1 — Core Rendering & Collision Fixes
- **Frame Generation Pacing & Midpoint Pose (`frame_gen.rs`, `frame_gen.wesl`, `pace.rs`):**
  - Implemented strict EMA midpoint frame pacing (`T_base * 0.5` sleep + spin-wait) so odd generated frames land halfway between rendered frames instead of `11 ms / 1 ms` bursts.
  - Odd frames reproject to exact midpoint pose (`t = 0.5`) when Frame Warp is off (strict monotonic `R_{k-1} → I_{k-0.5} → R_k`), preserving instant live Frame Warp orientation when enabled.
- **Frame Gen Cloud-Row & TAA Parity Fixes (`clouds.rs`, `frame_gen.rs`):**
  - Caught & fixed two genuine Frame Gen visual defects during M4 QA inspection:
    1. `clouds::prepare` now skips odd frames (`fg.on && !fg.even`) so `m.row` never advances past unmarched octahedral sky slices (eliminated diagonal black sky bands completely).
    2. Added `FgFrameCounter` + `sync_rendered_frame_count` (`RenderSystems::CreateViews`) advancing render-world `FrameCount` by `+1` strictly on rendered frames so Bevy's `prepare_taa_history_textures` alternates parity every rendered frame instead of locking onto an unwritten history buffer (eliminated dark puddle/SSR speckles).
  - Unit test: `frame_gen::tests::rendered_frame_count_alternates_parity_on_even_frames`.
- **Flicker-Free Walking Lights (`rays.rs`, `rays.wesl`):**
  - Added smooth 15 m distance fade, 12 m selection hysteresis, per-strip gain ramping, deterministic index ordering, and smoothed indoor/outdoor doorway gain blending.
  - Deterministic 40-frame walking luminance test (`3 m/s` along lit street + lobby doorway): max frame-to-frame luminance delta strictly `< 6%`.
- **Swept Pre-Collision Breakable Glass (`crates/shared`, `crates/client`):**
  - Runs swept pre-collision shatter detection *before* solid wall resolution (`>= 10.5 m/s`, forward sweep `vel * dt + 0.55 m`): shatters immediately on first impact tick, disables collider immediately, preserves ~95% horizontal speed, spawns glass shards + shatter SFX, and auto-resets after `45 s` or restart.
  - Prominent breakable glass panes placed near Starter Plaza in both Legacy and Reborn (`v11_fixes.rs`: 4/4 passed).

---

## Milestone 2 — 1:1 *PARKOUR Legacy* Physics, Tech & Gear Suite
Verified by `crates/shared/tests/v11_legacy_parity.rs` (10/10 passed) plus all existing movement/gear suites:
- **Backwards Wallrunning & `200 ms` Corner Persistence:** Removed forward-only checks; wallrun + dash work in any WASD direction including `S` and after `180°` Quickturns; `200 ms` minimum corner persistence enables clean Cut Dashes and Wrap-Arounds.
- **Mag Bounce Dash → Quickturn → 2nd Wallrun Dash:** Fixed arm tracking and strafe/facing-cone leeway across `W`, `W+A`, `W+D`, and `S`.
- **Low-Speed Edge Jump Curve + Coyote Frames:** Legacy uncharged Edge Jump scales smoothly from `~1.26x` at plain running speed (`<= 11 m/s`) up to `~1.75x` at high dash/slide speed (`>= 20 m/s`) with `100 ms` coyote frames (Charged Long Jump and Reborn preserve `off_edge_full`).
- **Pulse Thrusters Momentum Capacitor + Uncapper:** Tracks peak total speed (H + V) on HUD `Gauge::Thrust`; midair trigger converts stored speed into forward burst + lift while absorbing fall damage; 100% uncapped when Uncapper is active.
- **Core Tech & Updated 1.999995+/2026 Gears:**
  - Wallrun Dash MS capped at `100 ms` (`>= 13.5 m/s` min speed, pink Dash MS readout), Monkey Vault vertical fling, Slide Jump vs. flat Slide-Stop/Roll-Cancel Jump, Pogo bouncing, rising-only Coil Dash, Skydive Speedvault.
  - Winch Grappler (tap `E` pull, hold `E` swing, grapple onto ziplines, 3-hop B-Hop, Prop Dash), Cyber Arm (WCB cap `3.4 m`), Cyber Leg (midair Downshift steering), Phase Sword (Floor & Wall Parrying), Impulse RPG (`BackGear::RocketLauncher`, sandbox/free-roam only — banned from Ranked & Time Trials).
  - **Legacy Urban Polish:** Functional mechanical rooftop updraft turbine fans (bigger fan = stronger lift, zero sci-fi glow) + massive procedural clean-room facade billboards.

---

## Milestone 3 — Dedicated **Floor Is Lava** Mode (`PROTOCOL = 16`)
Verified by `crates/shared/tests/v11_lava_mode.rs` (3/3 passed) and `v10_multiplayer_modes.rs` (2/2 passed):
- **Separate Vertical Gauntlet Map (`crates/shared/src/city/lava.rs`):** Dedicated `~650×650 m` urban bowl with ZERO world bounce pads, spiraling street (`y = 0`) → 10 terraced towers → 3 stepped Apex Tower terraces (`218 → 240 → 262 → 285 m`) → Summit Beacon Dot at `(0.0, 286.5, 0.0)`. Styled authentically for both Legacy (brick/concrete/trusses/fans/billboards) and Reborn (glass/white/pipes/breakable panes).
- **Bot Climb Verification:**
  - Legacy: reached `y = 285.0 m` in `130.1 s` (lava at `248.3 m`, margin `+36.8 m`).
  - Reborn: reached `y = 285.0 m` in `115.7 s` (lava at `218.8 m`, margin `+66.2 m`).
- **Gameplay, Visuals & Multiplayer:** `LavaMatch` (`8 s` countdown, `y = -2 m` rising at `2.05 m/s`), animated procedural magma shader (`lava.wesl` + `lava.rs`), 64 pooled rising embers, warm underglow `PointLight`, 3D Summit Beacon + screen-projected HUD Summit Dot (distance + margin above lava), `Sfx::LavaRumble`, follow-spectator cam on elimination, Solo vs. 3 AI climbers + 2-client UDP sync, and `LavaProfile` persistence in `profile.toml`.

---

## Milestone 4 — Dual-Build Green Gate, Benchmarks & Visual QA

### Dual-Build Green Gate (0 Errors / 0 Warnings)
| Build Variant | Clippy (`-D warnings`) | Tests | Release Build |
| :--- | :---: | :---: | :---: |
| Portable Non-DLSS (`rustflags=[]`) | **0 warnings** | **701 / 701 passed** (45 suites) | **PASSED** (`39.34 s`) |
| Default DLSS (`--cfg dlss_sdk`) | **0 warnings** | **701 / 701 passed** (45 suites) | **PASSED** (`nvngx_dlss.dll` linked) |

### 1440p Ultra RTX 5080 Frame Gen Benchmark
`.\target\release\client.exe --solo --quality ultra --frame-gen on --bench 4 --time day --weather clear --windowed 2560x1440`
- **Avg FPS:** `191 fps` (base rendered `95 fps`: `381` real + `382` generated frames)
- **Median / 1% Low / Worst:** `176 fps` / `153 fps` / `7.1 ms`
- **Frame-Time StdDev:** **`0.84 ms`** (improved from `1.40 ms` pre-fix; 1% low jumped `+59%` from `96` to `153`)
- **GPU Total:** `1.2 ms` (`frame_gen/interpolate 0.07 ms`)
- **Frame Warp Mouse-to-Picture:** mean `0.16 ms`, median `0.15 ms`, 99% `0.61 ms`

### 50-Switch Live VRAM Soak (Including Live Floor Is Lava Switches)
`.\target\release\client.exe --solo --soak 50 --windowed 1280x720`
- **Result:** **`soak: PASSED -3.3 MB, assets [167, 17226, 333] then [167, 17226, 333]`**
- **0 leaked images, 0 leaked meshes, 0 leaked materials** across 50 live switches of `Legacy ↔ Reborn`, `Free Roam ↔ Floor Is Lava`, `Standard / Traced / PathTraced`, `DLSS / FSR / Off`, `Frame Gen`, and `Frame Warp`.

### Visual QA Screenshots (`build/qa_shots/`)
| Screenshot | Verified Result |
| :--- | :--- |
| `v11a_glass_and_thrusters.jpg` | **PASS** — Mid-shatter Starter Plaza lobby glass burst with flying shards, `DOOR SMASH` feed ping, clean interior lighting, glowing `THRUST CAPACITOR 26 m/s` bar. |
| `v11a_framegen_pacing.jpg` | **PASS** — 1920x1080 Ultra Reborn with `2x FG` active (`55 FPS (30 base · 2x FG)`): crystal-clear sky & volumetric clouds (zero black bands), clean puddle reflections (zero speckles). |
| `v11a_floor_is_lava.jpg` | **PASS** — Glowing molten magma bowl filling the `650×650 m` canyon below, multi-tier towers & skybridges, central 285 m Apex Tower + 3D Summit Beacon + HUD `SUMMIT 250m | +128m` dot, top pill `FLOOR IS LAVA | LAVA 83m | 3 alive | CLIMB TO SUMMIT!`. |
| `v11a_legacy_billboards_fans.jpg` | **PASS** — Mechanical yellow-collared rooftop updraft turbine fan lined up toward the `MEGATOWER SITE` facade billboard and Legacy skyscraper skyline (zero sci-fi glow). |
