# Parity scorecard

Every rule of the parity goal, what holds it, and what still needs a human. "Parity"
here means: the game does what the goal says PARKOUR Legacy does. Nobody has compared
the two side by side, and no numbers were taken from the other game. All names, models,
textures, sounds and music are original and made by code in this repository.

"Before" is the branch `backup/pre_full_legacy_parity`. One stud is 0.3 m.

Vaults, steering in the air, graphics and frame rates have changed since:
[POLISH_RT_REPORT.md](POLISH_RT_REPORT.md) has the current state.

## The five bugs

| Bug | Now | Test (`crates/shared/tests`) |
|---|---|---|
| Endless grapples in midair | One shot per airtime. Back on ground, a pad, a cable, the resetter or a perfect stim pull. Shots from the ground are free | `gear`: `the_winch_has_one_shot_in_the_air`, `only_ground_pads_cables_and_resets_reload_the_winch`, `a_shot_from_the_ground_is_free` |
| Grapple across the city | 10.5 m standing, 0.3 m more per m/s, 18.5 m at most (was 36 to 50). A pip and a mark at the crosshair show when it would hold | `gear`: `the_winch_reaches_thirty_five_studs_and_sixty_two_at_speed` |
| View tilts under the glider | 0.0 degrees, in both views, however hard the turn | `flight`: `the_horizon_stays_level_however_hard_the_turn`; through the real camera in `player.rs`: `the_glider_never_tilts_the_view` |
| No downshift out of a glide | Charge then Crouch, any gap up to the half second a charge lasts, in both downshift modes, never a tick late | `flight`: `charge_then_crouch_folds_the_glider_into_a_downshift` |
| No charge boost in a glide, combo lost | +8 m/s with the usual wait after it; speed brought into a glide is kept whole for 1.5 s; the combo goes on | `flight`: `charge_throws_the_glider_forward_and_then_has_to_come_back`, `a_charged_jump_carries_its_speed_into_the_glide`, `flying_keeps_the_combo_alive` |

## Gear

Everything has a model on the arm and on the runner, sounds, and is seen by others.

| Slot | Item | Held by |
|---|---|---|
| Right arm | 14 gloves, 12 to 26 wallclimb and 80 to 107 wallrun power | `boosts`: `every_glove_tier_is_unmistakably_better`; `gear`: `every_glove_tier_climbs_and_runs_further` |
| | Mastery: third boost, hidden timing | `arms`: `the_mastery_glove_has_a_third_climb_boost_in_it` |
| | Adaptive: grows with the level | `arms`: `the_adaptive_glove_grows_with_its_owner`; `models.rs` for its looks |
| | Anchor Hook | `arms`: `ropes_reach_fourteen_metres_and_both_together_twice_that` |
| | Cyber Arm: same side twice | `arms`: `the_cyber_arm_runs_twice_on_the_same_side` |
| | Vault Hook: 1.7 times the fall, 0.5 s early, 6 m forgiven | `arms`: three tests starting `the_vault_hook_` |
| Left arm | Tether Rope | `arms`: `a_rope_swings_from_an_anchor_spot_and_throws_forward`, `down_and_a_rope_stop_any_fall` |
| | Mag Rail, Winch Grappler, Clamp Gauntlet | `gear`: 28 tests |
| | Pulse Gauntlet | `arms`: `a_punch_comes_back_in_midair_only_once_both_are_gone`; `kit` |
| | Ice Axe, tap or hold | `arms`: `three_axes_an_airtime`, `the_axe_reels_in_and_holds`, `holding_or_tapping_the_axe_is_a_setting` |
| | Aero Redirector | `arms`: `the_redirector_turns_all_the_speed_there_is` |
| Back | Zipline Pack: three, both ways, taken back | `packs`: `three_cables_of_ones_own_and_no_more`, `a_cable_carries_both_ways`, `facing_a_cable_takes_it_back` |
| | Spring Pack, Apex Wingsuit, Kinetic Resetter | `kit`; `legacy_parity_audit`: `back_signatures` |
| | Overdrive Stim, double-height long jump | `gear`; `packs`: `crouch_and_the_stim_double_the_height_of_a_long_jump` |
| | Phase Sword | `packs`: `a_parry_turns_the_fall_into_speed`, `the_sword_goes_through_a_building_with_its_speed`, `held_it_slips_through_props_by_itself` |
| | Street Deck | `packs`: `the_deck_rides_faster_than_legs_and_ollies_by_itself`, `armed_in_midair_the_landing_rolls_on` |
| | Uncapper Module | `packs`: `the_uncapper_takes_the_limit_off` |
| Right leg | Impact Boots, Pulse Thrusters, Phase Boots | `gear`, `kit`, audit: `leg_signatures` |
| | Range Scope, Pocket Radio | `limbs`; wheel and view in `player.rs`: `both_legs_have_a_key_and_the_wheel_zooms_the_scope` |
| Left leg | Energy Can | `limbs`: `a_tap_drinks_and_gets_back_on_both_feet`, `a_thrown_can_is_one_more_jump` |
| | Cyber Leg | `limbs`: `the_leg_kicks_fifteen_metres_up_once_in_midair`, `the_leg_turns_long_jumps_and_downshifts`, `with_the_leg_a_wallrun_loses_nothing` |

## Flow, city and techniques

| Rule | Measured | Test |
|---|---|---|
| Flow | 0% at once, 150% after 25 s, 300% after 50 s with nothing on; each item takes exactly what its card says | `streets`: `flow_builds_over_fifty_seconds_and_gear_takes_its_share`; audit: `flow_starts_at_three_hundred_and_every_item_says_what_it_costs` |
| Anchor spots, doors, pyramids, mats | 317, 92, 270 and 334 in the default city | `city`: `anchor_spots_doors_and_pyramids_are_where_they_can_be_used` |
| Doors | Smashed at a run with no speed lost, opened at a walk | `streets`: `doors_give_way_and_cost_nothing` |
| Cable catches a deadly fall | Only with Down in the last 0.35 s | `streets`: `a_cable_stops_a_deadly_fall_only_for_ready_hands` |
| Skydiving | From 32 m/s; 50 lying flat, 74 head first, steered at 16 | `streets`: `long_falls_become_skydiving_that_can_be_steered` |
| Slides | 90 degrees in 0.45 s; a speed vault out of one gives 18.6 instead of 14.9 m/s | `streets`: three tests on slides |
| Quickturn | 20 ms, or instant | `player.rs`: `a_quickturn_is_a_snap` |

## The two audit loops

`legacy_parity_audit.rs` walks through the whole list. `handoffs.rs` throws random
input at 80 outfits, 24 runs each, and changes clothes in midair 7,500 times, checking
after every tick that nothing is left behind.

Found and fixed in the first loop:

- Legs stretched out after a coil without asking for room, into props.
- Gear taken off while in use went on working. A third boost outlived its glove.
- A pad ended a winch pull but left its cable hanging in the air.
- On a wallrun with the clamp, `E` took a nearby cable instead of switching the hold.

In the second:

- Wingsuit and Pulse Gauntlet kept their own limit with the uncapper switched off it.
- In third person the scope zoomed in on the back of the runner's head.
- A misplaced first pole could not be taken back.

Before that, while the tests for single pieces were being written:

- The Cyber Arm's second run was there but out of reach after a normal hop off.
- Riders of a shallow cable got stuck on the edge of the roof under it.

## Checks

| Check | Result |
|---|---|
| `cargo test --workspace` | 350 passed, 0 failed |
| `cargo clippy --workspace --all-targets`, release build | 0 warnings |
| Crossings and time trials, default city | 3,621 of 3,621; 64 of 64 on all four |
| Six other cities | 6 crossings fail in total, the same as before |
| New gear between two clients over UDP | `multiplayer`: `every_new_slot_and_tool_is_seen_by_others` |

Frames per second at 2560x1440, sunset, 6 s runs, RTX 5080:

| | Low | Medium | High | Ultra |
|---|---|---|---|---|
| Average | 361 | 248 | 230 | 157 |
| 1% low | 213 | 201 | 188 | 109 |

**Ultra is not reliably under 7.3 ms.** The average is, single frames took up to 9.9 ms.
The version from before this goal does no better on the same machine at the same time:
156 and 160 against 154 and 162 in one comparison, 143 in a later one. Earlier the same
day it reached 175. Other programs were running, and the driver holds the game at 60
whenever another window has the focus; the benchmark now says so when that happens.

## Chosen here, because the goal gave no number

- Flow cost of everything but the gloves up to Twin Star and the Vault Hook.
- Wallrun power from the Artisan Glove up (104 to 107), and both powers of the Anchor
  Hook and Cyber Arm.
- How power turns into feel: boost height grows with the 1.28th power of WCP, so the best
  glove keeps its eleven metres; wallrun time with the 2.5th power of WRP.
- Reach of ropes (14 m) and the axe (9 m), waits of the redirector (0.8 s), the can (8 s)
  and the leg on the ground (1.5 s), speed of the deck (17 m/s), size of the can's hop.
- The hook, cyber arm and vault hook share the slot with gloves, as asked, so they are
  worn instead of one.

## Needs a human

- **Feel.** Nobody has played this. Most likely to need tuning: how hard the keys pump on
  a rope, how far the Cyber Arm reaches back to a wall, the parry window (0.3 s), how
  sharply slides now turn, and the Vault Hook, which easily reaches its 45 m/s limit.
- **Sound.** The radio's four stations and all new effects were checked for level and
  clipping, not listened to.
- **Your eyes on the light.** Colour cycles and glowing gloves were seen in still
  pictures only.
- **The internet.** Multiplayer ran between programs on one machine.
- A thrown can is shown to others as an effect; they cannot jump off it.
- The low cable rails on roof edges and the masts of the anchor spots are not solid.

Pictures: `build/qa_shots/sheet_p1.jpg` (glider in hard turns), `v3_menu.png` (menu),
`sheet_p2.jpg`, `sheet_p2b.jpg`, `sheet_p2c.jpg` and `sheet_v3.jpg` (gear and city).
