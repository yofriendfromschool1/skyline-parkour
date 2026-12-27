# Vaults, air, latency, light and looks

What the polish goal asked for, what the game does now, how it was checked, and what
nobody has checked yet. "Before" is the branch `backup/pre_vault_air_rt_polish`. All
models, textures and sounds are original and made by code in this repository.

## Movement

| Asked for | Now, as measured by the tests | Test (`crates/shared/tests`) |
|---|---|---|
| No vault without a press | Running into a rail stops you at it. `Space` counts at the rail and up to 0.15 s before it, 0.52 s with the Vault Hook. Ledges need it too | `vaults` |
| Monkey Vault, tapped | 6.0 m/s up, feet 1.95 m high over a 1.05 m rail (a jump: 1.51 m) | `vaults` |
| Monkey Vault, held | 9.9 to 10.4 m/s up, feet 3.75 m high | `vaults` |
| Speed Vault | No height at all, +4.1 to 4.2 m/s up to 24 m/s, less above; holding `Space` changes nothing. Momentum follows the view: 90 degrees at 22.1 m/s without losing any | `vaults` |
| Steering in the air | 90 degrees in 0.21 s and 1.3 m at a run, 0.41 s at 22 m/s, no speed lost; back the way you came in 0.48 s | `air` |
| Stopping and landing where you want | From a run to a standstill in 0.21 s; aimed 2 to 9 m out, came down within 0.35 m | `air` |

Three older faults surfaced on the way and are fixed: a wallrun could start on the front
edge of a wall and end a moment later with the arm spent, feet slid up over 0.6 m kerbs
without a press, and a sword cut was allowed while a hard landing was still being judged.

The runner that checks the city now vaults by pressing `Space`, Monkey or Speed as the
line needs.

## Low latency

Three settings, all in the game's own code (`crates/client/src/pace.rs`). This is not
NVIDIA Reflex. Measured from reading mouse and keys until the card has finished the
picture, 2560x1440, Ultra, no frame cap, the modes run in turn, twice each:

| Low latency mode | What happens | Input to picture | FPS |
|---|---|---|---|
| Off | The engine queues as usual | 19.5 and 19.6 ms | 157 |
| On (1-Frame) | Input is read once the card has only the newest frame left | 12.4 and 12.5 ms | 155 |
| On + Input Pacing (default) | Predicts when the card comes free and reads input just in time | 11.5 and 11.6 ms | 151 |

- With ray tracing on: 25.5 ms off, 13.8 ms paced.
- With a cap of 120 the card is never busy and all modes sit at 11 ms. The cap itself now
  waits before the input is read; before, it waited after, which cost 7 ms.
- *On* was hollow at first: it only shortened the swap chain, which measured the same as
  *Off*. It now waits for the card. Pacing was 16 ms until it stopped counting the wait
  for presenting as work.
- The telemetry (`=`) shows frame time and this number live.
- Not included: the mouse and the monitor. Nobody pointed a camera at the screen.

## Light

| Mode | What it does | Runs on |
|---|---|---|
| Standard | Shadow maps, ambient occlusion, screen space reflections on High and Ultra, TAA | everything |
| Ray Traced GI | Hardware rays (`wgpu` ray queries through the scene of `bevy_solari`) for sunlight, one bounce and reflections, with a denoiser written here | cards with ray queries, under Vulkan |
| Path Traced | Twice the rays, three bounces | the same |

What you can see: shadow edges soften with distance, facades mirror the street behind the
camera, neon colours the roof it lies on. **Path Traced looks only slightly better than Ray
Traced** and costs another 14%. Without a capable card both fall back to Standard and the
menu says so; that was tried under DirectX 12.

Bevy's screen space reflections are patched when the game loads: they glittered on smooth
glass, counted the sky twice, and showed the player's own floating hands in windows. If a
later Bevy changes that shader, the patch is skipped with a warning.

There is no DLSS and no other upscaler.

## Speed

RTX 5080, 2560x1440, day, low latency on its default, 3 s of the built-in runner:

| | Average FPS | 1% low | Worst frame | The card's time per picture |
|---|---|---|---|---|
| Low | 298 | 206 | 5.1 ms | 3.1 ms |
| Medium | 223 | 163 | 6.8 ms | 4.3 ms |
| High | 180 | 135 | 8.6 ms | 5.3 ms |
| Ultra | 150 | 117 | 9.2 ms | 6.5 ms |
| High, Ray Traced | 132 | 107 | 9.9 ms | 7.4 ms |
| Ultra, Ray Traced | 116 | 93 | 11.2 ms | 8.4 ms |
| Ultra, Path Traced | 100 | 82 | 13.4 ms | 9.8 ms |

- **The card ran at 1.8 of its 3.1 GHz the whole time**, held there by something outside
  the game (the driver gives reason 0x400, which I could not identify). Expect more once
  that is gone.
- **Ultra is about 13% slower than before this goal**: 151 against 173 FPS, run in turn.
  That pays for real reflections. It was 18% until reflections, light shafts and shade
  were cut to the number of steps past which nobody could see a difference.
- Switching all modes live, 22 times in a row: no errors. A change of quality preset
  stops the picture for up to 0.5 s.

## Looks

- **Buildings:** cut edges on every block, fins and transoms on glass, piers on concrete,
  stone courses on brick, joints on panels, a coping round every roof. Visual only, up to
  12 cm deep, so nothing to bump into.
- **Runner and gloves:** new sculpted body, suit with seams and fabric, hands with
  fingers; all 18 right-arm items were looked at up close. Charge lights sit on the tools.
- **Animations:** Monkey is two hands and a tuck, Speed is one hand and a sweep, in both
  views; new poses for running on walls, boosts, slides, skydiving and the glider.
- **Loadout:** a glass panel with search and slot filters beside the runner, who turns to
  what you are choosing. A test checks at three window sizes and with every filter that no
  text overlaps, is cut off or stands in front of the runner.
- **HUD:** the vault sign lights up when a press would vault. The climb boost popup used to
  break in two lines and cover the next one; that and fading text shadows are fixed.
- **Sound:** steps differ by surface (concrete, metal, glass and more), the two vaults
  sound different, wind follows air speed, softer clicks in menus.

## Checks

| Check | Result |
|---|---|
| `cargo test --workspace` | 384 passed, 0 failed |
| `cargo clippy --workspace --all-targets`, release build | 0 warnings, 0 errors |
| Crossings, default city, with vaults by press | 3,621 of 3,621 |
| Time trials | 64 of 64 on all four: 23.8, 37.6, 49.6 and 77.6 s at best |
| Six other cities | 6 crossings fail in total (5 pads, 1 crane), as many as before |
| Two runners and a watcher over UDP | Moves, vaults, gear and names arrive (`mp.png`) |
| `config/` | Unchanged by any of this |

## Needs a human

- **Feel.** Nobody has played this by hand. Most likely to need tuning: how strongly the
  keys turn you in the air (`air_control`, `air_strafe_turn`), how long `Space` must be
  held for the high vault (0.13 s) and how early it counts. All but the last two are
  sliders under `F1`.
- **Sound.** Checked for level and clipping, never listened to.
- **Motion.** Pictures were judged as stills. Watch for grain in the traced modes while
  turning fast.
- **The internet.** Multiplayer ran between programs on one machine.
- Everyone who plays together needs this version: the network protocol is now 8.
- A springboard jump still triggers when `Space` is held through a jump at something low.

## Pictures

In `build/qa_shots/`:

- Hands and tools: `final_rail.png`, `final_winch.png`, `final_sword.png`, `zoom_gm.jpg`
- Monkey against Speed: `final_monkey.png`, `final_speed.png`, own view `final_monkey1.png`,
  `final_speed1.png`
- Standard, Ray Traced, Path Traced at day, sunset and night: `sheet_final_light.jpg`,
  `sheet_final_light0.jpg`
- Menus: `final_loadout.png`, `lo_back.png`, `final_graphics.png`
