# Skyline Parkour — V12 Release Report

**Backup branch:** `backup/pre_v12_video_parity_grappler_lava` (`6c54581`)
**Milestones:**
- M0 — Direct YouTube reference audit (`refs/VIDEO_AUDIT.md`, gitignored)
- M1 (`049b592`) — Strictly monotonic Frame Gen + 1 ms pacing, Pulse Thrusters fall damage, Reborn Sandbox tier picking, AI bot facing + articulated animations
- M2 (`03cbadb`) — Physically anchored Swing Bars, 3D Yank/Swing I–III forearm models + hook head + cable + target-lock reticle, Yank/Swing physics overhaul
- M3 (`93339aa`) — High-skill parkour **Floor Is Lava** redesign (Legacy & Reborn, `3.1%` truss/pipe gain)
- M4 — Dual release builds, 50-switch VRAM soak, 1440p Ultra RTX 5080 benchmarks, visual QA screenshots, and this report

---

## 1. Key Findings Adopted from `refs/VIDEO_AUDIT.md` (Milestone 0)
- Added `/refs` to `.gitignore` before fetching any media. Downloaded **17/23** English transcripts and extracted **14/14** `4×4` ffmpeg keyframe contact sheets across *PARKOUR Reborn* and *PARKOUR Legacy* reference videos; deleted all raw `.mp4` downloads immediately after sheet extraction.
- **Concrete deltas adopted into V12:**
  - **Yank Grappler** fires a crisp straight cable to a world-space target-lock reticle snapped cleanly onto roof ledge lips (`99z7RqV1Mdo`), with coyote-time jump preserving all `3` midair Yank III charges for Gumpy / God Gumpy / Wave Dash chains.
  - **Swing Grappler** latches overhead canyon faces/anchors with true pendulum tension (`Xlsw24oNhEM`, `oyPUia1LOD0`), Windmill whip speed gain, massive upswing release launch, Swing Gumpy, and **Swing Kick** wall velocity redirect.
  - **Gear silhouettes** (`nD3yAXHTsmw`): Launch Rail uses twin parallel dark-metal magnetic prongs with 3 glowing cyan pips; Spring Hook uses a compact vertical dark/blue circular-core chassis with underside prong latch.
  - **Swing Bars** in Reborn attach solidly to architectural steel brackets and gantries rather than floating midair poles.
  - **Legacy Thrust Capacitor** (`r6AXkUIke7U`, `WiTP0cPWdzU`) preserves real fall-damage risk while firing its horizontal+vertical capacitor burst.

---

## 2. Milestone 1 — Core Fixes & Strictly Monotonic Frame Gen
- **Strictly Monotonic 2× Frame Gen (`crates/client/src/frame_gen.rs`, `frame_gen.wesl`, `frame_warp.rs`, `pace.rs`):**
  - Replaced backward-stepping cadence with strict `R_0 → I_0.5 → R_1 → I_1.5 → R_2` presentation using signed backward midpoint motion vector lookup (`params.y = -0.5`).
  - Added Windows `1 ms` multimedia timer resolution (`timeBeginPeriod(1)` / RAII `TimerGuard`) and symmetric `FgPacer` midpoint pacing with EMA work compensation.
  - Kept `Frame Warp` from double-stepping on skipped odd frames (`active_odd`).
  - Automated 20-frame monotonicity test (`v12_frame_gen.rs` + `frame_gen::tests`) asserts **strictly positive camera position AND yaw deltas on every frame** with `max_delta / min_delta < 1.35` on both `warp_on = false` and `warp_on = true`.
  - **Live 1440p Ultra improvement:** Input→Present dropped **-2.8 ms (-21%)** on RT GI+FG+FW (`13.4 → 10.6 ms`) and **-3.5 ms (-24%)** on PT+FG+FW (`14.5 → 11.0 ms`).
- **Pulse Thrusters (`Thrust Jump`) Fall Damage (`movement.rs`, `kit.rs`, `harm.rs`):**
  - Removed fall-damage immunity (`self.fall_over()`) from `jet_jump` and tracked `thrust_fall_debt` alongside `fall_peak`.
  - Verified in `v12_fixes.rs` and `legacy_parity_audit.rs`: unrolled lethal drops take real fall damage/death after firing Pulse Thrusters, while a crisp timed **Landing Roll** or **Safety Mat** survives cleanly.
- **Reborn Sandbox Unlock Fix (`loadout_ui.rs`, `loadout.rs`):**
  - Fixed parent/child hover picking priority (`Pick::RebornTier` over parent `Pick::RebornPrimary`), enlarged tier buttons (`I / II / III`), removed duplicate `Pickable::IGNORE`, and displayed exact live stats (`TIER X · N CHARGES · M m`).
  - Verified `Yank I/II/III` (`24/30/38 m`, `1/2/3` charges) and `Swing I/II/III` (`30/38/48 m`, `1/2/3` charges) are unlocked, selectable, and immediately active in Sandbox.
- **AI Bot Facing & Articulated Animations (`modes.rs`, `modes_client.rs`):**
  - Fixed inverted horizontal raycast X in `ModeBot::step_bot`, added `bot_facing_yaw` (travel vector or inward climb-wall normal), added `BotVisualYaw`, scheduled `tick_modes.before(rig::animate)`, and fed live velocity/state into `rig::Drive(RigInput)`.
  - Verified facing yaw within `±10°` across all 8 cardinal/diagonal headings + truss climbs, and confirmed joint pose matrices actively animate across run/air/wallrun/slide/truss.

---

## 3. Milestone 2 — Anchored Swing Bars, 3D Reborn Grapplers & Physics Overhaul
- **Zero Floating Swing Bars (`world.rs`, `city/reborn.rs`, `city/lava.rs`):**
  - Added `mounts: [Vec3; 2]` to `SwingBar` and replaced the old floating vertical sticks with three architectural steel mount builders: `add_cantilever_swing_bar` (bolted roof baseplates + vertical posts + outrigger booms + 45° diagonal gusset braces + overhead tie beam), `add_bridge_arch_swing_bar` (roof-to-roof steel truss girders + cross-sill base beams), and `add_wall_bracket_swing_bar`.
  - Automated geometry tests in `v12_fixes.rs` and `v11_lava_mode.rs` verify **100% of Swing Bars** in Reborn Free-Roam AND Reborn Floor Is Lava bolt within `≤ 0.35 m` of solid `Building`/`Route` geometry and metal brackets.
- **Full 3D Reborn Hardware, Hook Head, Cable & Target-Lock Reticle (`models.rs`, `viewmodel.rs`, `rig.rs`, `fx.rs`, `hud.rs`):**
  - Added distinct multi-part procedural 3D meshes for **Yank Grappler I–III**, **Swing Grappler I–III**, **Launch Rail**, and **Spring Hook** (1st-person viewmodel, 3rd-person arm mount, and `Tab` Reborn Kit Showroom via `Dress::reborn`).
  - Live dorsal charge LEDs (`1 / 2 / 3`), target-lock LED, spinning cable spool drum, disappearing muzzle hook during active cable flight, 3D `OwnHookHead`, color-coded Yank/Swing cables, latch sparks + point-light flash on both `HookFired` and `Roped`, and world-projected **`XX m [E]`** target-lock reticle bracket (zero legacy strings).
- **Overhauled Physics (`movement/reborn.rs`, `movement/ropes.rs`, `v12_grapplers.rs`):**
  - **Yank I–III:** `24 / 30 / 38 m`, `1 / 2 / 3` air charges, generous 8-ray aim cone + `2.45 m` roof-lip snap, coyote triple-grapple preservation, active `MoveState::Swing` cable pull (`cable().is_some()`), momentum-preserving release into Wumpy / Gumpy / God Gumpy, and downward Wave Dash.
  - **Swing I–III:** `30 / 38 / 48 m`, `1 / 2 / 3` air charges, upward canyon wall auto-snap fan, true pendulum arc converting drop into tangential speed, `WASD` steering, Windmill whip, upswing release launch + Swing Gumpy, and Swing Kick wall velocity redirect.

---

## 4. Milestone 3 — Floor Is Lava Parkour Redesign (Legacy & Reborn)
- Completely replaced V11a's ladder-walking spiral in `crates/shared/src/city/lava.rs` with genuine vertical parkour gauntlets (`y = 0 → 285 m`, **zero** bounce pads, **zero** landing mats, **single `10 m` truss/pipe connector**).
- Added `Leg::Updraft` in `crates/shared/src/bot.rs` and equipped Reborn lava bots with `RebornLoadout::default()` + `Dress::reborn`.
- **Legacy Floor Is Lava:** Breakable street glass lobby, rooftop Vault Rails, angled **Billboard Wallrun Alleys**, 24 m high-speed zipline, 9 industrial updraft turbines, flanking **WCB/Double-WCB twin-wall chimneys**, construction crane booms, and one `10 m` steel truss.
- **Reborn Floor Is Lava:** Sunlit breakable **Glass Atrium**, Vera angled billboard wallrun canyon, **physically anchored overhead Swing Bars**, 24 m Mag-Rope zipline, chevron boost wall, rooftop turquoise pools, 9 wind-tunnel turbines, and one `10 m` yellow climb pipe.
- **Verified Live Bot Climbs (`v11_lava_mode.rs`):**
  - **Legacy:** reached `y = 285.0 m` in **`83.8 s`** (lava at `153.3 m`, **`+131.7 m` margin**), live truss gain **`8.8 m (3.1% < 15%)`**, `wallrun = true`, `zip = true`.
  - **Reborn:** reached `y = 285.0 m` in **`90.3 s`** (lava at `166.7 m`, **`+118.3 m` margin**), live pipe gain **`8.9 m (3.1% < 15%)`**, `wallrun = true`, `zip = true`, `SwingBar = true`.

---

## 5. Verification Gates, Dual Builds & Benchmarks

### Green Gate Summary
- **`cargo test --workspace --no-fail-fast`:** **`722 passed, 0 failed`** (+13 new tests vs V11b's 709)
- **`cargo clippy --workspace --all-targets -- -D warnings`:** **`0 warnings, 0 errors`**
- **DLSS-enabled release build (`target/release/client.exe`):** Clean (`49.46 s`)
- **Portable non-DLSS release build (`target-portable/release/client.exe`):** Clean (`49.46 s`)
- **50-switch live VRAM soak (`--solo --mode reborn --soak 50 --windowed 1280x720`):** **`PASSED -8.6 MB`**, assets flat `[168, 17230, 333] → [168, 17230, 333]` (zero leaks)

### 1440p Ultra RTX 5080 Benchmarks (`--bench 5 --mode reborn --windowed 2560x1440 --preset ultra`)

| Config | V11b Avg FPS | V12 Avg FPS | V12 1% Low | V12 Worst (ms) | V11b Input→Present | V12 Input→Present | Warped Mouse |
|---|---:|---:|---:|---:|---:|---:|---:|
| Standard Native | 164 | **164** | 114 | 9.2 | — | 10.6 ms | — |
| Standard DLSS | 181 | **181** | 125 | 8.8 | — | 10.4 ms | — |
| RT GI Native | 136 | **137** | 97 | 11.2 | — | 11.8 ms | — |
| RT GI DLSS | 161 | **159** | 111 | 9.8 | — | 11.1 ms | — |
| RT GI DLSS+RR | 112 | **113** | 80 | 13.8 | — | 13.7 ms | — |
| **RT GI DLSS+RR+FG+FW** | 143 | **139** | **117** | **9.0** | 13.4 ms | **10.6 ms (-21%)** | **0.15 ms** |
| PathTraced Native | 131 | **131** | 94 | 11.6 | — | 12.1 ms | — |
| PathTraced DLSS | 156 | **155** | 111 | 10.3 | — | 11.3 ms | — |
| PathTraced DLSS+RR | 106 | **105** | 75 | 14.0 | — | 14.4 ms | — |
| **PathTraced DLSS+RR+FG+FW** | 132 | **130** | **111** | **9.7** | 14.5 ms | **11.0 ms (-24%)** | **0.15 ms** |

*Frame Gen parity:* RT GI `347 real + 347 generated` (`69 fps` base → `139 fps` displayed); PT `324 real + 325 generated` (`65 fps` base → `130 fps` displayed).

---

## 6. Visual QA Screenshots (`build/qa_shots/`, gitignored)
All 4 final QA screenshots were visually inspected directly:
- `build/qa_shots/v12_grapplers_3d.jpg` — 1st-person **Yank Grappler III** with glowing LEDs + live **`22 m [E]`** target-lock reticle on the roof lip + `PRK TECH` billboard; 1st-person **Swing Grappler III** curved vermilion/gold launcher with twin-prong head; `Tab` **Reborn Kit Showroom** showing `SANDBOX: ON`, **Yank I/II/III** (`38 m`) and **Swing I/II/III** (`48 m`) unlocked & equipped on the 3D runner.
- `build/qa_shots/v12_swingbars_anchored.jpg` — Close-up of Swing Canyon crimson bars bolted flush to dark-steel roof baseplates, vertical posts, overhead tie beams, outrigger booms, and 45° diagonal gussets (plus next two anchored gantries visible across the skyline — zero floating poles!).
- `build/qa_shots/v12_floor_is_lava_parkour.jpg` — Side-by-side **Legacy** (billboard wallrun alley, yellow crane, molten magma, forward-running animated bot, `SUMMIT 244m | +15m`) and **Reborn** (anchored crimson Swing Bar gantry across glass towers, `17 m [E]` reticle lock, molten magma, forward-running animated bot in Reborn kit, `SUMMIT 244m | +15m`, zero legacy bleed).
- `build/qa_shots/v12_framegen_monotonic.jpg` — 2560×1440 Ultra Frame Gen `--fg-split` under live `--flick 2200` rotation: razor-sharp on both sides of the split line, crisp 1st-person Yank Grappler I model, zero ghosting or viewmodel smearing.
