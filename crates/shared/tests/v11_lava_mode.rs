//! Floor Is Lava: that the tower is parkour alone, and that a runner can climb it in time.

use shared::GameMode;
use shared::bot::{Bot, Leg};
use shared::city::City;
use shared::glam::Vec3;
use shared::modes::{LAVA_RISE_RATE, LAVA_START_Y, LavaMatch, LavaPhase};
use shared::movement::{MoveState, PlayerSim, Tuning};
use shared::progress::Progress;
use shared::world::{Role, Solid, Surface};

#[test]
fn lava_map_is_parkour_and_nothing_else_with_anchored_swing_bars() {
    for mode in [GameMode::Legacy, GameMode::Reborn] {
        let city = City::generate_lava(shared::DEFAULT_SEED, mode);
        assert!(city.is_lava_map, "{mode:?} must set is_lava_map");
        assert!(city.fans.is_empty() && city.features.fans.is_empty(), "{mode:?}: no fans");
        assert!(city.features.pads.is_empty(), "{mode:?}: no bounce pads");
        assert!(city.features.mats.is_empty(), "{mode:?}: no landing mats");
        assert!(city.features.trusses.is_empty(), "{mode:?}: no ladders or pipes");
        assert!(city.features.zips.is_empty() && city.trams.is_empty(), "{mode:?}: no cables to ride");
        assert!(city.features.anchors.is_empty(), "{mode:?}: nothing to swing to on a grappler");
        let summit = city.lava_summit.expect("lava summit beacon must exist");
        assert!(summit.y >= 285.0, "{mode:?} summit must be >= 285m, got {}", summit.y);

        let course = &city.courses[0];
        for w in &course.path {
            assert!(!matches!(w.leg, Leg::Truss | Leg::Pad | Leg::Updraft | Leg::Zip | Leg::Glide | Leg::Hook(_)), "{mode:?}: {w:?} is not parkour");
        }
        assert!(course.path.iter().any(|w| matches!(w.leg, Leg::Wallrun(_))), "{mode:?} must include billboard wallruns");
        assert!(course.path.iter().any(|w| matches!(w.leg, Leg::Corridor(_))), "{mode:?} must include a wallrun canyon");
        assert!(course.path.iter().any(|w| w.leg == Leg::Chimney), "{mode:?} must include wall-climb shafts");
        assert!(course.path.iter().filter(|w| w.leg == Leg::Ledge).count() > 20, "{mode:?} must include ledge climbing");
        assert!(city.features.doors.len() >= 5, "{mode:?} must include breakable glass corridors");

        if mode == GameMode::Reborn {
            assert!(city.features.bars.len() >= 2, "Reborn lava map must include anchored Swing Bars");
            assert!(course.path.iter().any(|w| w.leg == Leg::SwingBar), "Reborn lava route must swing bars");
            // Every bar hangs from something: its mounts are on a building, with metal there.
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
    let mut failed = Vec::new();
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

        let (mut reached, mut wallrun, mut bar, mut climbed, mut vaulted) = (false, false, false, false, false);
        for _ in 0..120 * 240 {
            let input = bot.think(&p, &world, dt);
            p.step(&input, &world, &city.features, &tune, dt);
            assert!(p.state != MoveState::Truss, "{mode:?}: nothing here is a ladder");
            wallrun |= p.state.is_wallrun();
            bar |= p.state == MoveState::SwingBar;
            climbed |= p.state == MoveState::WallClimb;
            vaulted |= p.state == MoveState::Vault;
            match_state.update_pos(0, p.pos);
            let (elim, won) = match_state.step(dt);
            if !elim.is_empty() {
                break;
            }
            if won == Some(0) {
                reached = true;
                break;
            }
        }
        let report = format!(
            "{mode:?}: y={:.1}, lava {:.1}, leg {}/{}, t={:.1}s, state {:?}, wallrun={wallrun} climb={climbed} vault={vaulted} bar={bar}",
            p.pos.y, match_state.lava_y, bot.next, bot.path.len(), match_state.elapsed_s, p.state
        );
        println!("Floor Is Lava {report}");
        if !(reached && wallrun && climbed && vaulted && (bar || mode == GameMode::Legacy)) {
            failed.push(report);
        }
    }
    assert!(failed.is_empty(), "the bot did not make it:\n{}", failed.join("\n"));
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
