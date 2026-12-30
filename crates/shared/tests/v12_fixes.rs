//! V12 Milestone 1 verification tests:
//! 1. Legacy Pulse Thrusters (Thrust Jump) preserve real fall damage (no fall immunity!).
//! 2. Reborn Sandbox unlocks & equips Yank I/II/III & Swing I/II/III with exact charges & ranges.
//! 3. AI Bot facing yaw matches travel direction & climb-wall normal across all headings.

use glam::{Vec2, Vec3};
use shared::loadout::{LegGear, Loadout, RebornPrimary};
use shared::modes::{ModeBot, bot_facing_yaw};
use shared::movement::{MoveEvent, MoveInput, MoveState, PlayerSim, Trick, Tuning, yaw_of};
use shared::progress::Progress;
use shared::world::{BoxWorld, Features, LandingMat, Role, Solid, Surface, Truss};
use shared::{GameMode, SIM_DT};
use std::f32::consts::{PI, TAU};

fn angle_diff(a: f32, b: f32) -> f32 {
    ((a - b + PI).rem_euclid(TAU) - PI).abs()
}

fn flat_floor() -> Solid {
    Solid::from_min_max(
        Vec3::new(-120.0, -2.0, -120.0),
        Vec3::new(120.0, 0.0, 120.0),
        Surface::Concrete,
        Role::Ground,
    )
}

#[test]
fn pulse_thrusters_preserve_fall_damage_on_unrolled_drop_and_survive_roll_or_mat() {
    let tune = Tuning::default();
    let world = BoxWorld::new(&[flat_floor()]);
    let empty = Features::default();

    // 1. Unrolled drop from lethal height (28 m) + midair Thrust Jump -> real fall damage / death!
    let mut unrolled = PlayerSim::new(Vec3::new(0.0, 28.0, 0.0), 0.0);
    unrolled.loadout = Loadout { leg: LegGear::Thrusters, ..Default::default() };
    unrolled.thrusters_key = true;
    unrolled.vel = Vec3::new(0.0, 0.0, -6.0);
    let mut fired = false;
    let mut hurt_or_died = false;
    for _ in 0..1200 {
        let fire_now = !fired && unrolled.pos.y <= 3.5 && unrolled.vel.y < -18.0;
        let inp = MoveInput { wish: Vec2::Y, leg: fire_now, yaw: 0.0, ..Default::default() };
        unrolled.step(&inp, &world, &empty, &tune, SIM_DT);
        if unrolled.events.contains(&MoveEvent::Trick(Trick::JetJump)) {
            fired = true;
        }
        if unrolled.events.iter().any(|e| matches!(e, MoveEvent::HardLanding { .. } | MoveEvent::Died)) {
            hurt_or_died = true;
        }
        if unrolled.state == MoveState::Dead || (fired && unrolled.grounded && unrolled.state != MoveState::Stagger) {
            break;
        }
    }
    assert!(fired, "Thrust Jump must still fire midair");
    assert!(
        hurt_or_died && (unrolled.health < 100.0 || unrolled.state == MoveState::Dead),
        "unrolled Thrust Jump MUST take real fall damage: hp={}, state={:?}, vel={:?}",
        unrolled.health,
        unrolled.state,
        unrolled.vel
    );

    // 2. Exact same 28 m drop + midair Thrust Jump + crisp timed Landing Roll -> survives cleanly!
    let mut rolled = PlayerSim::new(Vec3::new(0.0, 28.0, 0.0), 0.0);
    rolled.loadout = Loadout { leg: LegGear::Thrusters, ..Default::default() };
    rolled.thrusters_key = true;
    rolled.vel = Vec3::new(0.0, 0.0, -6.0);
    let mut fired = false;
    let mut burst_spd = 0.0f32;
    let mut did_roll = false;
    for _ in 0..1200 {
        let fire_now = !fired && rolled.pos.y <= 3.5 && rolled.vel.y < -18.0;
        let roll_now = fired && rolled.vel.y < -2.0 && rolled.pos.y < 1.25;
        let inp = MoveInput { wish: Vec2::Y, leg: fire_now, down: roll_now, yaw: 0.0, ..Default::default() };
        rolled.step(&inp, &world, &empty, &tune, SIM_DT);
        if rolled.events.contains(&MoveEvent::Trick(Trick::JetJump)) {
            fired = true;
            burst_spd = rolled.speed();
        }
        if rolled.events.iter().any(|e| matches!(e, MoveEvent::Rolled(_))) {
            did_roll = true;
        }
        if rolled.state == MoveState::Dead || (fired && rolled.grounded && did_roll) {
            break;
        }
    }
    assert!(fired && burst_spd >= 18.0, "Thrust Jump must keep its stored speed burst: spd={burst_spd:.2}");
    assert!(did_roll, "pressing Down before impact after Thrust Jump must execute a Landing Roll");
    assert_eq!(rolled.health, 100.0, "crisp Landing Roll after Thrust Jump must survive cleanly");
    assert_ne!(rolled.state, MoveState::Dead);

    // 3. Same 28 m drop + midair Thrust Jump onto a Safety Mat -> survives cleanly!
    let mat_feat = Features::new(
        vec![],
        vec![LandingMat { pos: Vec3::new(0.0, 0.0, -14.0), half: Vec2::new(20.0, 20.0) }],
        vec![],
    );
    let mut matted = PlayerSim::new(Vec3::new(0.0, 28.0, 0.0), 0.0);
    matted.loadout = Loadout { leg: LegGear::Thrusters, ..Default::default() };
    matted.thrusters_key = true;
    matted.vel = Vec3::new(0.0, 0.0, -6.0);
    let mut fired = false;
    for _ in 0..1200 {
        let fire_now = !fired && matted.pos.y <= 3.5 && matted.vel.y < -18.0;
        matted.step(&MoveInput { wish: Vec2::Y, leg: fire_now, yaw: 0.0, ..Default::default() }, &world, &mat_feat, &tune, SIM_DT);
        if matted.events.contains(&MoveEvent::Trick(Trick::JetJump)) {
            fired = true;
        }
        if fired && matted.grounded {
            break;
        }
    }
    assert!(fired && matted.health == 100.0 && matted.state != MoveState::Dead);
}

#[test]
fn sandbox_unlocks_yank_and_swing_tiers_ii_and_iii_with_exact_charges_and_ranges() {
    let mut prog = Progress::default();
    assert!(prog.has_reborn_tier(1));
    assert!(!prog.has_reborn_tier(2));
    assert!(!prog.has_reborn_tier(3));

    prog.sandbox = true;
    for tier in [1u8, 2, 3] {
        assert!(prog.has_reborn_tier(tier), "Sandbox must unlock tier {tier}");
        for primary in [RebornPrimary::YankGrappler, RebornPrimary::SwingGrappler] {
            assert!(prog.has_reborn_primary(primary));
            prog.reborn_loadout.primary = primary;
            prog.reborn_loadout.set_tier(primary, tier);
            assert_eq!(prog.reborn_loadout.primary_tier(), tier);
            assert_eq!(prog.reborn_loadout.max_air_charges(), tier);

            let mut sim = PlayerSim::new(Vec3::ZERO, 0.0);
            sim.mode = GameMode::Reborn;
            sim.reborn_loadout = prog.reborn_loadout;
            assert_eq!(sim.reborn_air_charges_left(), (tier, tier));
        }
    }
    assert_eq!(RebornPrimary::YankGrappler.tier_range_m(1), 24.0);
    assert_eq!(RebornPrimary::YankGrappler.tier_range_m(2), 30.0);
    assert_eq!(RebornPrimary::YankGrappler.tier_range_m(3), 38.0);
    assert_eq!(RebornPrimary::SwingGrappler.tier_range_m(1), 30.0);
    assert_eq!(RebornPrimary::SwingGrappler.tier_range_m(2), 38.0);
    assert_eq!(RebornPrimary::SwingGrappler.tier_range_m(3), 48.0);
}

#[test]
fn ai_bot_facing_yaw_matches_travel_direction_and_truss_normal_within_10_deg() {
    let world = BoxWorld::new(&[flat_floor()]);
    let empty = Features::default();
    let tune = Tuning::default();
    let max_err = 10.0f32.to_radians();

    let headings = [
        Vec3::new(0.0, 0.0, -30.0),
        Vec3::new(22.0, 0.0, -22.0),
        Vec3::new(30.0, 0.0, 0.0),
        Vec3::new(22.0, 0.0, 22.0),
        Vec3::new(0.0, 0.0, 30.0),
        Vec3::new(-22.0, 0.0, 22.0),
        Vec3::new(-30.0, 0.0, 0.0),
        Vec3::new(-22.0, 0.0, -22.0),
    ];

    for target in headings {
        let mut bot = ModeBot::new(1, "Runner 1", Vec3::new(0.0, 0.05, 0.0), target, GameMode::Reborn);
        let mut vis_yaw = 0.0f32;
        for _ in 0..90 {
            bot.step_bot(target, false, true, Vec3::ZERO, &world, &empty, &tune, SIM_DT);
            vis_yaw = bot_facing_yaw(&bot.sim, vis_yaw, SIM_DT);
        }
        let travel = Vec3::new(bot.sim.vel.x, 0.0, bot.sim.vel.z);
        assert!(travel.length() > 2.0, "bot should be running toward {target:?}, vel={travel:?}");
        let want = yaw_of(travel);
        let err = angle_diff(vis_yaw, want);
        assert!(
            err <= max_err,
            "target={target:?}: visual yaw {:.1} deg vs travel yaw {:.1} deg (err={:.1} deg)",
            vis_yaw.to_degrees(),
            want.to_degrees(),
            err.to_degrees()
        );
    }

    // Truss climbing: bot must face into the truss (`-normal`), NOT away or sideways!
    let truss_feat = Features::default().with_trusses(vec![Truss {
        base: Vec3::new(0.0, 0.0, -1.0),
        height: 12.0,
        normal: Vec3::Z,
        half_width: 0.5,
        pipe: false,
    }]);
    let mut climber = PlayerSim::new(Vec3::new(0.0, 0.05, -0.45), 0.0);
    let mut vis_yaw = PI * 0.5;
    for _ in 0..40 {
        climber.step(&MoveInput { wish: Vec2::Y, yaw: 0.0, ..Default::default() }, &world, &truss_feat, &tune, SIM_DT);
        vis_yaw = bot_facing_yaw(&climber, vis_yaw, SIM_DT);
    }
    assert_eq!(climber.state, MoveState::Truss);
    let want_truss = yaw_of(-Vec3::Z);
    let err = angle_diff(vis_yaw, want_truss);
    assert!(err <= max_err, "climbing bot yaw {:.1} deg vs truss inward yaw {:.1} deg", vis_yaw.to_degrees(), want_truss.to_degrees());
}

#[test]
fn all_reborn_swing_bars_are_physically_anchored_to_solid_architecture() {
    use shared::city::City;
    use shared::world::Role;

    let city = City::generate_mode(shared::DEFAULT_SEED, GameMode::Reborn);
    assert!(!city.features.bars.is_empty(), "Reborn city must contain Swing Bars");

    let arch_solids: Vec<&Solid> = city
        .solids
        .iter()
        .filter(|s| matches!(s.role, Role::Building | Role::Route))
        .collect();
    let metal_solids: Vec<&Solid> = city
        .solids
        .iter()
        .filter(|s| s.role == Role::Decor && s.surface == Surface::Metal)
        .collect();

    let point_dist_to_solid = |p: Vec3, s: &Solid| -> f32 {
        let local = s.rot.inverse() * (p - s.center);
        let q = local.abs() - s.half;
        q.max(Vec3::ZERO).length()
    };

    for (i, bar) in city.features.bars.iter().enumerate() {
        for (mi, &mount) in bar.mounts.iter().enumerate() {
            let min_arch_dist = arch_solids
                .iter()
                .map(|s| point_dist_to_solid(mount, s))
                .fold(f32::INFINITY, f32::min);
            assert!(
                min_arch_dist <= 0.35,
                "SwingBar #{i} mount[{mi}] at {mount:?} (bar pos={:?}) is FLOATING ({min_arch_dist:.3} m from nearest Building/Route solid!)",
                bar.pos
            );
            let min_bracket_dist = metal_solids
                .iter()
                .map(|s| point_dist_to_solid(mount, s))
                .fold(f32::INFINITY, f32::min);
            assert!(
                min_bracket_dist <= 0.35,
                "SwingBar #{i} mount[{mi}] at {mount:?} lacks a bolted steel baseplate/bracket (nearest metal={min_bracket_dist:.3} m)"
            );
        }
        // Check both ends of the horizontal crimson bar meet real metal clamp/hanger hardware.
        for s in [-1.0f32, 1.0] {
            let end = bar.pos + bar.axis * (s * (bar.half_len + 0.18));
            let min_end_metal = metal_solids
                .iter()
                .map(|ms| point_dist_to_solid(end, ms))
                .fold(f32::INFINITY, f32::min);
            assert!(
                min_end_metal <= 0.30,
                "SwingBar #{i} end {end:?} is detached from steel bracket/hanger ({min_end_metal:.3} m)"
            );
        }
    }
}
