//! V12 Milestone 2C verification tests for Reborn Yank (I–III) & Swing (I–III) Grapplers.

use glam::{Vec2, Vec3};
use shared::loadout::{RebornLoadout, RebornPrimary};
use shared::movement::{MoveEvent, MoveInput, MoveState, PlayerSim, Trick, Tuning};
use shared::world::{BoxWorld, Features, Role, Solid, Surface};
use shared::{GameMode, SIM_DT};

fn reborn(pos: Vec3, primary: RebornPrimary, tier: u8) -> PlayerSim {
    let mut s = PlayerSim::new(pos, 0.0);
    s.mode = GameMode::Reborn;
    let mut rl = RebornLoadout { primary, ..Default::default() };
    rl.set_tier(primary, tier);
    s.reborn_loadout = rl;
    s
}

#[test]
fn yank_grappler_tiers_ranges_charges_ledge_snap_and_cable_pull() {
    let tune = Tuning::default();
    let floor = Solid::from_min_max(Vec3::new(-40.0, -2.0, -80.0), Vec3::new(40.0, 0.0, 40.0), Surface::White, Role::Ground);
    // Test wall at varying distances.
    for (tier, expected_range) in [(1u8, 24.0f32), (2, 30.0), (3, 38.0)] {
        assert_eq!(RebornPrimary::YankGrappler.tier_range_m(tier), expected_range);
        let wall_in = Solid::from_min_max(
            Vec3::new(-12.0, 0.0, -(expected_range - 2.0) - 2.0),
            Vec3::new(12.0, 12.0, -(expected_range - 2.0)),
            Surface::White,
            Role::Building,
        );
        let world_in = BoxWorld::new(&[floor, wall_in]);
        let feat = Features::default();
        let mut s = reborn(Vec3::new(0.0, 10.0, 0.0), RebornPrimary::YankGrappler, tier);
        s.grounded = false;
        // Aim just below the roof lip (eye=11.65 m, roof=12.0 m) -> ledge-lip snap pulls latch cleanly to y = 12.0!
        s.pitch = 0.0;
        let senses = s.senses(&world_in, &feat, &tune);
        let lock = senses.lock_point.expect("Yank must report world lock_point inside range");
        assert!(lock.y >= 11.9, "Yank T{tier} must snap onto roof lip (got y={:.2})", lock.y);
        assert!(senses.target.is_some());

        // Fire E -> enters MoveState::Swing with live cable()!
        s.step(&MoveInput { left: true, yaw: 0.0, pitch: 0.0, ..Default::default() }, &world_in, &feat, &tune, SIM_DT);
        assert_eq!(s.state, MoveState::Swing, "Yank T{tier} must enter active Swing cable pull");
        assert!(s.cable().is_some(), "Yank T{tier} must expose live 3D cable anchor during pull");
        assert_eq!(s.reborn_air_charges_left(), (tier - 1, tier));

        // Release with Space after brief pull -> preserves/adds high forward & upward momentum!
        for _ in 0..8 {
            s.step(&MoveInput { yaw: 0.0, pitch: 0.0, ..Default::default() }, &world_in, &feat, &tune, SIM_DT);
        }
        s.step(&MoveInput { jump: true, yaw: 0.0, pitch: 0.0, ..Default::default() }, &world_in, &feat, &tune, SIM_DT);
        assert_eq!(s.state, MoveState::Air);
        assert!(s.cable().is_none(), "cable must retract upon release");
        assert!(s.speed() >= 14.9 && s.vel.y >= 6.5, "Yank T{tier} release lost momentum: vel={:?}", s.vel);
    }

    // Out-of-range check: Tier 1 (24 m) misses a 34 m wall; Tier 3 (38 m) locks it!
    let far_wall = Solid::from_min_max(Vec3::new(-12.0, 0.0, -36.0), Vec3::new(12.0, 14.0, -34.0), Surface::White, Role::Building);
    let far_world = BoxWorld::new(&[floor, far_wall]);
    let feat = Features::default();
    let mut t1 = reborn(Vec3::new(0.0, 8.0, 0.0), RebornPrimary::YankGrappler, 1);
    t1.grounded = false;
    assert!(t1.senses(&far_world, &feat, &tune).lock_point.is_none());
    let mut t3 = reborn(Vec3::new(0.0, 8.0, 0.0), RebornPrimary::YankGrappler, 3);
    t3.grounded = false;
    assert!(t3.senses(&far_world, &feat, &tune).lock_point.is_some());
}

#[test]
fn yank_iii_coyote_preserves_all_three_charges_and_wave_dash_and_gumpy_chain() {
    let tune = Tuning::default();
    let floor = Solid::from_min_max(Vec3::new(-40.0, -2.0, -80.0), Vec3::new(40.0, 0.0, 40.0), Surface::White, Role::Ground);
    let wall = Solid::from_min_max(Vec3::new(-20.0, 0.0, -26.0), Vec3::new(20.0, 26.0, -24.0), Surface::White, Role::Building);
    let world = BoxWorld::new(&[floor, wall]);
    let feat = Features::default();

    // 1. Coyote preservation: fire Yank III right after leaving ground -> still keeps 3 air charges!
    let mut s = reborn(Vec3::new(0.0, 0.05, 0.0), RebornPrimary::YankGrappler, 3);
    s.step(&MoveInput { yaw: 0.0, ..Default::default() }, &world, &feat, &tune, SIM_DT);
    assert!(s.grounded);
    // Simulate stepping off an edge (still within 0.14 s coyote window).
    s.grounded = false;
    s.step(&MoveInput { left: true, yaw: 0.0, pitch: 0.25, ..Default::default() }, &world, &feat, &tune, SIM_DT);
    assert_eq!(s.reborn_air_charges_left(), (3, 3), "coyote Yank III must preserve all 3 air charges");

    // 2. Downward Wave Dash near floor fires high-speed horizontal skim.
    let mut wd = reborn(Vec3::new(0.0, 4.0, 0.0), RebornPrimary::YankGrappler, 2);
    wd.grounded = false;
    wd.pitch = -0.55;
    wd.step(&MoveInput { left: true, yaw: 0.0, pitch: -0.55, ..Default::default() }, &world, &feat, &tune, SIM_DT);
    assert!(wd.events.contains(&MoveEvent::Trick(Trick::WaveDash)), "downward yank near floor must trigger WaveDash");
    assert!(wd.speed() >= 20.0, "WaveDash must produce blistering forward speed, got {:.2}", wd.speed());

    // 3. God Gumpy chain: downward grapple -> wait out 0.20 s cooldown -> upward grapple -> Space with W!
    let mut gg = reborn(Vec3::new(0.0, 6.0, 0.0), RebornPrimary::YankGrappler, 3);
    gg.grounded = false;
    gg.step(&MoveInput { left: true, yaw: 0.0, pitch: -0.55, ..Default::default() }, &world, &feat, &tune, SIM_DT);
    for _ in 0..32 {
        gg.step(&MoveInput { yaw: 0.0, pitch: 0.45, ..Default::default() }, &world, &feat, &tune, SIM_DT);
    }
    // Upward yank attaches & arms upward/wumpy state.
    gg.step(&MoveInput { left: true, yaw: 0.0, pitch: 0.45, ..Default::default() }, &world, &feat, &tune, SIM_DT);
    for _ in 0..6 {
        gg.step(&MoveInput { yaw: 0.0, pitch: 0.45, ..Default::default() }, &world, &feat, &tune, SIM_DT);
    }
    gg.step(&MoveInput { jump: true, wish: Vec2::Y, yaw: 0.0, pitch: 0.45, ..Default::default() }, &world, &feat, &tune, SIM_DT);
    assert_eq!(gg.state, MoveState::Air);
    assert!(gg.vel.y > 0.8, "expected upward launch after Yank release, got {:?}", gg.vel);
    gg.step(&MoveInput { jump: false, wish: Vec2::Y, yaw: 0.0, pitch: 0.1, ..Default::default() }, &world, &feat, &tune, SIM_DT);
    gg.step(&MoveInput { jump: true, wish: Vec2::Y, yaw: 0.0, pitch: 0.1, ..Default::default() }, &world, &feat, &tune, SIM_DT);
    assert!(
        gg.events.iter().any(|e| matches!(e, MoveEvent::Trick(Trick::Gumpy | Trick::GodGumpy | Trick::Wumpy))),
        "chaining grapple-down -> grapple-up -> Space must trigger Gumpy/GodGumpy (events={:?})",
        gg.events
    );
}

#[test]
fn swing_grappler_tiers_auto_snap_pendulum_speed_windmill_upswing_and_swing_kick() {
    let tune = Tuning::default();
    let floor = Solid::from_min_max(Vec3::new(-40.0, -2.0, -80.0), Vec3::new(40.0, 0.0, 40.0), Surface::White, Role::Ground);
    // Tall glass canyon tower ahead (NO anchor entities needed — upward canyon auto-snap grabs wall!).
    let tower = Solid::from_min_max(Vec3::new(-18.0, 0.0, -34.0), Vec3::new(18.0, 42.0, -30.0), Surface::FacadeGlass, Role::Building);
    let world = BoxWorld::new(&[floor, tower]);
    let feat = Features::default();

    for (tier, range) in [(1u8, 30.0f32), (2, 38.0), (3, 48.0)] {
        assert_eq!(RebornPrimary::SwingGrappler.tier_range_m(tier), range);
    }

    // 1. Upward canyon auto-snap finds overhead building face even when aiming slightly low!
    let mut s = reborn(Vec3::new(0.0, 12.0, 0.0), RebornPrimary::SwingGrappler, 2);
    s.grounded = false;
    s.pitch = 0.02;
    let senses = s.senses(&world, &feat, &tune);
    let lock = senses.lock_point.expect("Swing must auto-snap overhead canyon wall");
    assert!(lock.y > 13.0, "auto-snapped point must be overhead (y={:.2})", lock.y);
    assert_eq!(senses.anchor, Some(lock));

    // 2. Real pendulum arc converts drop into high tangential forward speed + Windmill whip!
    let mut p = reborn(Vec3::new(0.0, 26.0, 0.0), RebornPrimary::SwingGrappler, 3);
    p.grounded = false;
    p.vel = Vec3::new(0.0, -2.0, -10.0);
    p.pitch = 0.25;
    let anchor_feat = Features::default().with_anchors(vec![Vec3::new(0.0, 38.0, -18.0)]);
    p.step(&MoveInput { left: true, yaw: 0.0, pitch: 0.25, ..Default::default() }, &world, &anchor_feat, &tune, SIM_DT);
    assert_eq!(p.state, MoveState::Tether, "Swing Grappler must enter real pendulum MoveState::Tether");
    assert!(p.cable().is_some(), "Swing Grappler must expose live 3D cable anchor");
    assert_eq!(p.reborn_air_charges_left(), (2, 3));

    let mut peak_spd = p.speed();
    let mut windmill = false;
    for _ in 0..70 {
        p.step(&MoveInput { wish: Vec2::new(0.45, 1.0), yaw: 0.0, pitch: 0.15, ..Default::default() }, &world, &anchor_feat, &tune, SIM_DT);
        peak_spd = peak_spd.max(p.speed());
        if p.events.contains(&MoveEvent::Trick(Trick::Windmill)) {
            windmill = true;
        }
    }
    assert!(peak_spd >= 16.5, "pendulum swing must build strong forward speed (peak={peak_spd:.2})");
    assert!(windmill, "pumping/steering mid-swing must trigger Windmill");

    // 3. Upswing Space release launches with massive forward + upward momentum!
    p.step(&MoveInput { jump: true, wish: Vec2::Y, yaw: 0.0, pitch: 0.15, ..Default::default() }, &world, &anchor_feat, &tune, SIM_DT);
    assert_eq!(p.state, MoveState::Air);
    assert!(p.cable().is_none());
    assert!(p.speed() >= 18.0 && p.vel.y >= 5.0, "upswing release must launch hard (vel={:?})", p.vel);

    // 4. Swing Kick: hold E beside a wall + Space redirects velocity with burst!
    let side_wall = Solid::from_min_max(Vec3::new(0.85, 0.0, -30.0), Vec3::new(4.0, 20.0, 30.0), Surface::White, Role::Building);
    let sw_world = BoxWorld::new(&[floor, side_wall]);
    let mut sk = reborn(Vec3::new(0.0, 8.0, 0.0), RebornPrimary::SwingGrappler, 2);
    sk.grounded = false;
    sk.vel = Vec3::new(0.0, 0.0, -10.0);
    sk.yaw = 0.35; // aim away/diagonally from wall
    sk.step(&MoveInput { left: true, jump: true, yaw: 0.35, ..Default::default() }, &sw_world, &feat, &tune, SIM_DT);
    assert!(sk.events.contains(&MoveEvent::Trick(Trick::SwingKick)), "holding E near wall + Space must trigger SwingKick");
    assert!(sk.speed() >= 19.0 && sk.vel.y >= 7.5, "SwingKick must burst fast & up (vel={:?})", sk.vel);
}
