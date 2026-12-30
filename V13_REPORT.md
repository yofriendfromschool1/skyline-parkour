# Skyline Parkour — V13 Release Report

**Backup branches:** `backup/pre_v13_lava_fg_crash_polish` (`c0654e7`), `backup/pre_v13_finish` (`99ba874`)
**Milestones:**
- **M1 (`99ba874`)** — Permanently fixed the `Reborn ↔ Legacy` `Entity despawned` crash (reproduced with `arms_transparency = 0.8`) + safe child-attachment helper + clippy lint banning panicking entity commands
- **M2 (`f48a66c`)** — Cleanly removed in-game Frame Generation (preserving Frame Warp, DLSS SR/RR, FSR 1, and Input Pacing intact)
- **M3 (`4c39b57`)** — Rebuilt **Floor Is Lava** (Legacy & Reborn) as 100% pure skill parkour (zero fans, zero bounce pads, zero landing mats, zero ladders/pipes, zero ziplines, skip gear stowed)
- **M4 (`1d41826`, `dab7d50`)** — Visual & UI polish pass from real screenshots, plus fixing the Reborn Floor Is Lava HUD to show stowed gear honestly

---

## 1. M1 — `Reborn ↔ Legacy` `Entity despawned` Crash Fix (`99ba874`)

- **Root cause reproduced:** With see-through arms or body enabled (the user's `config/settings.toml` has `arms_transparency = 0.8`), switching `Legacy ↔ Reborn` allowed `viewmodel::see_through` to hang its veil overlay onto a garment entity that `viewmodel::dress` or `rig::attire` was despawning in the same frame, panicking with Bevy's `Entity despawned` error.
- **Fixes applied:**
  - Ordered `viewmodel::dress`, `viewmodel::animate`, `viewmodel::body`, and `rig::attire` strictly ahead of `viewmodel::see_through` so garments finish changing before any veil is applied.
  - Added `crates/client/src/safe_cmd.rs::try_add_child` which checks liveness of both parent and child when deferred commands apply, and despawns orphaned children if the parent is gone.
  - Added `crates/client/clippy.toml` banning panicking `EntityCommands` methods (`insert`, `remove`, `despawn`, `add_child`) so regressions fail `cargo clippy -- -D warnings`.
  - Keyed city-dependent caches on a city generation counter so rebuilds reset cleanly even when seed and mode match.
  - Extracted `main`'s real wiring into `game()` so `crates/client/src/v13_mode_swap.rs` runs the full schedule headlessly through real menu clicks with `arms_transparency = 0.8`, asserting equal entity/asset counts lap after lap. Confirmed it fails on the pre-fix code with the exact `Entity despawned` panic.
- **50-switch live VRAM soak** (`--solo --soak 50 --windowed 1280x720 --fade 1.0,0.8`): **`PASSED -4.6 MB`**, assets flat `[167, 17375, 333] → [167, 17375, 333]`, **0 panics**.
  - *Note:* When DLSS is off, Bevy's built-in contrast-adaptive sharpening emits benign `WARN` (non-crashing) `Entity despawned` logs on camera teardown; this is upstream Bevy behavior and does not crash or leak.

---

## 2. M2 — Clean Removal of Frame Generation (`f48a66c`)

- **Why removed:** On Bevy/wgpu's single GPU queue and single acquired swapchain image, holding back a generated frame to space it evenly leaves the GPU idle and yields *fewer* displayed frames than Frame Gen off. Measured at 1440p Ultra Reborn on RTX 5080:
  - Frame Gen Off: **171 FPS** shown (171 real)
  - V12 Frame Gen (committed): **210 FPS** shown (105 real)
  - WIP midpoint pacer (discarded, preserved in `git stash`): **105 FPS** shown (53 real)
- **Removed cleanly:** Frame Generation render pipeline (`frame_gen.rs`, `frame_gen.wesl`), CLI flags (`--fg`, `--fg-split`), Graphics Settings toggle, HUD/telemetry readouts, and Frame Gen-only tests.
- **Preserved intact:** Frame Warp (`On (Native GPU)`), Low Latency Mode (`Off / On / On + Input Pacing`), DLSS Super Resolution + Ray Reconstruction, AMD FSR 1, and Display Sync. Backwards-compatible `config/settings.toml` parsing ignores legacy FG keys without warnings (covered by a unit test).

---

## 3. M3 — Pure Skill Parkour **Floor Is Lava** (`4c39b57`)

- Replaced V12's updraft-fan tower in `crates/shared/src/city/lava.rs` with a single **9-tier set-back spire (`y = 0 → 285 m`, summit dot at `286.5 m`)** in both Legacy and Reborn modes.
- **Strict anti-cheese guarantees (enforced in `crates/shared/tests/v11_lava_mode.rs`):**
  - `city.fans.is_empty()` and `city.features.fans.is_empty()` (**0** updraft fans)
  - `city.features.pads.is_empty()` (**0** bounce pads)
  - `city.features.mats.is_empty()` (**0** landing mats)
  - `city.features.trusses.is_empty()` (**0** ladders/trusses/pipes)
  - `city.features.zips.is_empty()` and `city.trams.is_empty()` (**0** ziplines/cables)
  - `city.features.anchors.is_empty()` (**0** grappler anchors)
  - Skip gear is stowed in both Legacy (`Loadout::climbers()`) and Reborn (primary/cable/utility disabled).
- **Pure-parkour climb features:** Each tier provides two climbable faces built from stepped ledges, wall-climb shafts, angled billboard wallruns, braced wallrun canyons, gaps, breakable glass corridors (`>= 5` doors), and — in Reborn — physically anchored crimson Swing Bars (mount distance verified `<= 0.35 m` from solid architecture and steel brackets).
- **Live bot verification & pacing:**
  - Lava rise rate tuned to **`1.35 m/s`** (was `2.05 m/s`), reaching the summit around `220 s`.
  - Solo AI bot completes the full street-to-`285 m` climb in **~140 s** in both Legacy and Reborn (beating the lava comfortably), and a second test verifies the opposite face of every single tier is also climbable.

---

## 4. M4 — Visual, Character, UI & World Polish (`1d41826`, `dab7d50`)

- **UI & menus:** Fixed Play Modes breadcrumb/subtitle and restored missing menu row icons across Play Modes and Pause so labels align cleanly; kept the Summit Dot indicator clear of the top Floor Is Lava banner.
- **Reborn Floor Is Lava HUD honesty (`dab7d50`):** Screenshot inspection caught that the Reborn HUD still displayed an active Swing Grappler, target-lock reticle, and `[ATTACH] [E]` prompt even though gear is stowed on the lava tower. Cleared those senses on `is_lava_map` and displayed `Stowed` in the top-right gear bar, with regression test `menu::tests::the_reborn_gear_bar_says_stowed_up_the_lava_tower` (verified failing pre-fix, passing post-fix).
- **Character & world:** Refined the stowed Street Deck so it reads as a skateboard/deck rather than a flat plank; finished large white Reborn walls cleanly instead of streaked/board-marked concrete; refined foliage leaves to smaller, denser leaf-shaped silhouettes; softened high cirrus wisps in `clouds.wesl` so they no longer look like harsh sky paint strokes.

---

## 5. Verification Gates

| Check | Result |
|---|---|
| `cargo test --workspace --no-fail-fast` | **715 passed, 0 failed** (183 client unit + 4 server unit + 15 server integration + 513 shared unit/integration) |
| `cargo clippy --workspace --all-targets -- -D warnings` (DLSS) | **0 warnings, 0 errors** |
| `cargo clippy --workspace --all-targets -- -D warnings` (portable non-DLSS) | **0 warnings, 0 errors** |
| `cargo build --release --workspace` (DLSS-enabled) | **Clean** |
| `cargo build --release --workspace` (portable non-DLSS) | **Clean** |
| 50-switch live VRAM soak (`--fade 1.0,0.8`) | **PASSED (-4.6 MB)**, assets `[167, 17375, 333]` → `[167, 17375, 333]` |

---

## 6. 1440p Ultra RTX 5080 Benchmarks (`--windowed 2560x1440 --quality ultra --bench 5`)

Clean idle-GPU matrix (`bench.tsv`, stddev `0.53–0.78 ms`) comparing V13 M1 (`99ba874`, `before`) against V13 M4 (`1d41826`, `after`):

| Mode | Lighting | Upscale | Before (FW On) | After (FW On) | After (FW Off) |
|---|---|---|---:|---:|---:|
| Legacy | Standard | Native | 154 fps | **151 fps** | 153 fps |
| Legacy | Standard | FSR 67% | 182 fps | **182 fps** | 184 fps |
| Legacy | Standard | DLSS Q | *fallback* | **156 fps** | 157 fps |
| Legacy | RT GI | Native | 109 fps | **107 fps** | 109 fps |
| Legacy | RT GI | FSR 67% | 151 fps | **149 fps** | 152 fps |
| Legacy | RT GI | DLSS Q | *fallback* | **129 fps** | 131 fps |
| Legacy | RT GI | DLSS+RR | *fallback* | **93 fps** | 93 fps |
| Legacy | Path Traced | Native | 103 fps | **104 fps** | 103 fps |
| Legacy | Path Traced | FSR 67% | 144 fps | **142 fps** | 143 fps |
| Legacy | Path Traced | DLSS Q | *fallback* | **125 fps** | 126 fps |
| Legacy | Path Traced | DLSS+RR | *fallback* | **85 fps** | 85 fps |
| Reborn | Standard | Native | 175 fps | **175 fps** | 178 fps |
| Reborn | Standard | FSR 67% | 229 fps | **228 fps** | 232 fps |
| Reborn | Standard | DLSS Q | *fallback* | **193 fps** | 197 fps |
| Reborn | RT GI | Native | 148 fps | **145 fps** | 147 fps |
| Reborn | RT GI | FSR 67% | 208 fps | **207 fps** | 209 fps |
| Reborn | RT GI | DLSS Q | *fallback* | **169 fps** | 172 fps |
| Reborn | RT GI | DLSS+RR | *fallback* | **120 fps** | 122 fps |
| Reborn | Path Traced | Native | 142 fps | **139 fps** | 142 fps |
| Reborn | Path Traced | FSR 67% | 201 fps | **198 fps** | 201 fps |
| Reborn | Path Traced | DLSS Q | *fallback* | **163 fps** | 166 fps |
| Reborn | Path Traced | DLSS+RR | *fallback* | **113 fps** | 113 fps |

- Every Native and FSR 67% configuration matches M1 within ±1–3 fps (noise), confirming **zero performance regression** from the Floor Is Lava rebuild or visual polish pass.
- *Honesty note:* In the initial `bench.tsv` sweep, the staged `before` binary was missing `nvngx_dlss*.dll` beside it, so its DLSS/RR rows fell back to native (*fallback*). A follow-up rerun with the DLLs staged confirmed DLSS executed on both binaries, but background desktop GPU load (`13–63%`) and two unfocused `after` RR runs (`NOT VALID: in the background`) made exact before/after DLSS deltas too noisy to quote reliably.

---

## 7. Visual QA Screenshots (`build/qa_shots/`, gitignored)

- `build/qa_shots/v13_lava_pure_parkour.jpg` — Legacy & Reborn 9-tier `285 m` Floor Is Lava pure-parkour towers, billboard wallruns, WCB walls, anchored crimson Swing Bars, rising magma, Summit Dot, and stowed gear HUD (`PRIMARY / CABLE / UTILITY Stowed`).
- `build/qa_shots/v13_character_polish.jpg` — Front, 3/4 back, back, and 1st-person hands in daylight and sunset across Legacy and Reborn (including polished Street Deck).
- `build/qa_shots/v13_ui_and_city_polish.jpg` — Main Menu, Play Modes, Pause (Legacy & Reborn), Reborn Kit Showroom, Legacy Gear & Gloves, Time Trials Board, Settings, and Legacy/Reborn cityscapes across Day, Dusk, and Night.
