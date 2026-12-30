//! V12 Floor Is Lava integration & parkour bot-climb verification tests (Legacy + Reborn).

use shared::GameMode;
use shared::bot::{Bot, Leg};
use shared::city::City;
use shared::glam::Vec3;
use shared::modes::{LAVA_RISE_RATE, LAVA_START_Y, LavaMatch, LavaPhase};
use shared::movement::{MoveState, PlayerSim, Tuning};
use shared::progress::Progress;
use shared::world::{Role, Solid, Surface};

#[test]
fn lava_map_has_zero_bounce_pads_less_than_15pct_trusses_and_anchored_swing_bars() {
    for mode in [GameMode::Legacy, GameMode::Reborn] {
        let city = City::generate_lava(shared::DEFAULT_SEED, mode);
        assert!(city.is_lava_map, "{mode:?} must set is_lava_map");
        assert!(city.features.pads.is_empty(), "{mode:?} lava map must have ZERO world bounce pads");
        assert!(city.features.mats.is_empty(), "{mode:?} lava map must have ZERO landing mats");
        let summit = city.lava_summit.expect("lava summit beacon must exist");
        assert!(summit.y >= 285.0, "{mode:?} summit must be >= 285m, got {}", summit.y);
        assert!(!city.courses.is_empty(), "{mode:?} lava map must expose primary climb course");
        assert!(!city.fans.is_empty(), "{mode:?} lava map must include updraft turbines");
        assert!(!city.features.zips.is_empty(), "{mode:?} lava map must include a zipline");

        // Hard rule: < 15% of vertical elevation gain from trusses/pipes!
        let course = &city.courses[0];
        let mut static_truss_gain = 0.0f32;
        for w in course.path.windows(2) {
            if w[1].leg == Leg::Truss {
                static_truss_gain += (w[1].pos.y - w[0].pos.y).max(0.0);
            }
        }
        let pct = static_truss_gain / 285.0 * 100.0;
        assert!(
            pct < 15.0,
            "{mode:?} Floor Is Lava static truss gain MUST be < 15%, got {static_truss_gain:.1} m ({pct:.1}%)"
        );

        // Real parkour diversity assertions.
        assert!(course.path.iter().any(|w| matches!(w.leg, Leg::Wallrun(_))), "{mode:?} must include wallrun alleys");
        assert!(course.path.iter().any(|w| w.leg == Leg::Updraft), "{mode:?} must include updraft turbines");
        assert!(course.path.iter().any(|w| w.leg == Leg::Zip), "{mode:?} must include zipline");

        if mode == GameMode::Reborn {
            assert!(city.features.trusses.iter().all(|t| t.pipe), "Reborn lava map must use vertical climb pipes");
            assert!(!city.features.doors.is_empty(), "Reborn lava map must include breakable glass atria");
            assert!(city.features.bars.len() >= 2, "Reborn lava map must include anchored Swing Bars");
            assert!(course.path.iter().any(|w| w.leg == Leg::SwingBar), "Reborn lava route must swing bars");

            // Every single Swing Bar in Reborn Floor Is Lava must be physically anchored!
            let arch: Vec<&Solid> = city.solids.iter().filter(|s| matches!(s.role, Role::Building | Role::Route)).collect();
            let metal: Vec<&Solid> = city.solids.iter().filter(|s| s.role == Role::Decor && s.surface == Surface::Metal).collect();
            let dist = |p: Vec3, s: &Solid| (s.rot.inverse() * (p - s.center)).abs().max(s.half).distance(s.half);
            for (i, bar) in city.features.bars.iter().enumerate() {
                for (mi, &m) in bar.mounts.iter().enumerate() {
                    let da = arch.iter().map(|s| dist(m, s)).fold(f32::INFINITY, f32::min);
                    let dm = metal.iter().map(|s| dist(m, s)).fold(f32::INFINITY, f32::min);
                    assert!(da <= 0.35 && dm <= 0.35, "Reborn Lava SwingBar #{i} mount[{mi}] detached (arch={da:.2}, metal={dm:.2})");
                }
            }
        }
    }
}

#[test]
fn bot_climbs_floor_is_lava_street_to_summit_before_lava_in_legacy_and_reborn() {
    let dt = 1.0 / 120.0;
    let tune = Tuning::default();
    for mode in [GameMode::Legacy, GameMode::Reborn] {
        let city = City::generate_lava(shared::DEFAULT_SEED, mode);
        let world = city.world();
        let course = &city.courses[0];
        let summit = city.lava_summit.expect("summit");
        let start = course.path[0].pos;
        let mut p = PlayerSim::new(start, course.start_yaw);
        p.mode = mode;
        let mut bot = Bot::new(course.path.clone(), start);
        let mut match_state = LavaMatch::new(summit, vec![(0, "Climber".into(), start)]);

        let mut max_y = 0.0f32;
        let mut reached = false;
        let mut live_truss_gain = 0.0f32;
        let mut saw_wallrun = false;
        let mut saw_zip = false;
        let mut saw_swing_bar = false;
        let max_steps = 120 * 140; // up to 140 s
        for _ in 0..max_steps {
            let y_prev = p.pos.y;
            let input = bot.think(&p, &world, dt);
            p.step(&input, &world, &city.features, &tune, dt);
            if p.state == MoveState::Truss && p.pos.y > y_prev {
                live_truss_gain += p.pos.y - y_prev;
            }
            if p.state.is_wallrun() {
                saw_wallrun = true;
            }
            if p.state == MoveState::Zipline {
                saw_zip = true;
            }
            if p.state == MoveState::SwingBar {
                saw_swing_bar = true;
            }
            max_y = max_y.max(p.pos.y);
            match_state.update_pos(0, p.pos);
            let (elim, won) = match_state.step(dt);
            assert!(
                elim.is_empty(),
                "{mode:?} bot was caught by lava at y={:.1} (lava_y={:.1}, leg {}/{}, t={:.1}s, state={:?})",
                p.pos.y,
                match_state.lava_y,
                bot.next,
                bot.path.len(),
                match_state.elapsed_s,
                p.state,
            );
            if won == Some(0) || p.pos.distance(summit) <= 4.2 {
                reached = true;
                break;
            }
            if bot.done() && p.pos.y >= summit.y - 2.5 {
                reached = true;
                break;
            }
        }
        assert!(
            reached,
            "{mode:?} bot failed to reach summit before lava: max_y={max_y:.1}, pos={:?}, lava_y={:.1}, leg {}/{}, t={:.1}s, wallrun={saw_wallrun}, zip={saw_zip}, bar={saw_swing_bar}",
            p.pos,
            match_state.lava_y,
            bot.next,
            bot.path.len(),
            match_state.elapsed_s,
        );
        let pct = live_truss_gain / 285.0 * 100.0;
        assert!(pct < 15.0, "{mode:?} live truss climb MUST be < 15%, got {live_truss_gain:.1} m ({pct:.1}%)");
        assert!(saw_wallrun, "{mode:?} bot must actually wallrun!");
        assert!(saw_zip, "{mode:?} bot must actually ride the zipline!");
        if mode == GameMode::Reborn {
            assert!(saw_swing_bar, "Reborn bot must actually swing on anchored Swing Bars!");
        }
        println!(
            "Floor Is Lava [{mode:?}] PASSED: y={:.1}m in {:.1}s (lava={:.1}m, truss={live_truss_gain:.1}m / {pct:.1}%, wallrun={saw_wallrun}, zip={saw_zip}, bar={saw_swing_bar})",
            p.pos.y,
            match_state.elapsed_s,
            match_state.lava_y,
        );
    }
}

#[test]
fn lava_match_countdown_elimination_last_survivor_and_profile_toml() {
    let summit = Vec3::new(0.0, 286.5, 0.0);
    let mut m = LavaMatch::new(
        summit,
        vec![
            (1, "Alice".into(), Vec3::new(0.0, 0.5, 0.0)),
            (2, "Bob".into(), Vec3::new(2.0, 12.0, 0.0)),
        ],
    );
    assert_eq!(m.phase, LavaPhase::Countdown);
    assert_eq!(m.lava_y, LAVA_START_Y);

    // During 8s head-start countdown, lava stays at start height and nobody dies.
    for _ in 0..79 {
        let (elim, won) = m.step(0.1);
        assert!(elim.is_empty() && won.is_none());
        assert_eq!(m.lava_y, LAVA_START_Y);
    }
    // Transition into rising phase.
    m.step(0.2);
    assert_eq!(m.phase, LavaPhase::Rising);

    // Advance until lava rises past Alice at y=0.5 -> Alice eliminated, Bob wins as last survivor!
    let mut elim_alice = false;
    let mut bob_won = false;
    for _ in 0..30 {
        let (elim, won) = m.step(0.1);
        if elim.contains(&1) {
            elim_alice = true;
        }
        if won == Some(2) {
            bob_won = true;
            break;
        }
    }
    assert!(elim_alice && bob_won, "expected Alice eliminated & Bob last survivor win");
    assert_eq!(m.phase, LavaPhase::Finished);
    assert!(m.lava_y > LAVA_START_Y && m.rise_rate == LAVA_RISE_RATE);

    // Verify serde round-trip of Progress with LavaProfile (plain u32 fields — strictly TOML-safe).
    let mut prog = Progress::default();
    prog.lava.record_win(GameMode::Legacy, 74_200);
    prog.lava.record_win(GameMode::Legacy, 80_000);
    prog.lava.record_win(GameMode::Reborn, 68_500);
    assert_eq!(prog.lava.wins(GameMode::Legacy), 2);
    assert_eq!(prog.lava.best_ms(GameMode::Legacy), 74_200);
    assert_eq!(prog.lava.wins(GameMode::Reborn), 1);
    assert_eq!(prog.lava.best_ms(GameMode::Reborn), 68_500);
    let encoded = postcard::to_allocvec(&prog.lava).expect("serialize LavaProfile");
    let decoded: shared::modes::LavaProfile = postcard::from_bytes(&encoded).expect("deserialize LavaProfile");
    assert_eq!(decoded, prog.lava);
}
