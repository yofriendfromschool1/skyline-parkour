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

