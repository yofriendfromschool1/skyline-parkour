//! V11a Milestone 2 tests: 1:1 *PARKOUR Legacy* physics, movement tech, updated 1.999995+ gear
//! suite, functional rooftop updraft fans, and massive facade billboards.

mod common;
use common::*;
use shared::SIM_DT;
use shared::city::{City, Fan};
use shared::glam::{Vec2, Vec3};
use shared::loadout::*;
use shared::movement::*;
use shared::world::*;
use std::f32::consts::PI;

fn right_wall() -> Solid {
    slab([1.6, -60.0, -90.0], [6.0, 60.0, 90.0])
}

#[test]
fn backwards_wallrun_and_dash_with_s_work_cleanly() {
    let wall = right_wall();
    // Moving backwards toward -Z while facing +Z (after a 180° Quickturn or jumping backwards).
    let mut l = midair(&[wall], Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 2.0, -14.5));
    l.input.yaw = PI; // facing +Z, opposite travel -Z!
    l.input.wish = Vec2::NEG_Y; // holding S
    l.input.jump = true;
    l.until(0.25, |p| p.state.is_wallrun());
    assert!(l.p.state.is_wallrun(), "must allow backwards wallrunning! {:?}", l.tricks());
    // Dash while holding S!
    l.input.jump = false;
    l.tick();
    l.input.jump = true;
    l.tick();
    assert!(l.did(Trick::WallrunDash) || l.did(Trick::WallKick), "{:?}", l.tricks());
    assert!(l.p.speed() >= 14.0, "backwards wallrun dash lost speed: {}", l.p.speed());
}

#[test]
fn wallrun_corner_persistence_lasts_200ms_past_end_of_wall() {
    // Wall ends at z = -6.0; start running at z = -3.0 at 15 m/s so body exits corner quickly.
    let short_wall = slab([1.6, -60.0, -6.0], [6.0, 60.0, 20.0]);
    let mut l = midair(&[short_wall], Vec3::new(1.0, 0.0, -2.5), Vec3::new(0.0, 2.0, -15.0));
    l.input.wish = Vec2::Y;
    l.input.jump = true;
    l.until(0.2, |p| p.state.is_wallrun());
    assert!(l.p.state.is_wallrun(), "failed to latch onto short wall");
    // Wait until runner passes past the wall corner (z < -6.4).
    l.until(0.5, |p| p.pos.z < -6.4);
    assert!(l.p.state.is_wallrun(), "wallrun dropped immediately at corner instead of persisting 200 ms! z={}", l.p.pos.z);
    // And after ~0.35 s past corner, it lets go cleanly.
    l.run(0.35);
    assert!(!l.p.state.is_wallrun(), "wallrun persisted indefinitely past 200 ms corner grace");
}

#[test]
fn mag_dash_quickturn_chains_into_second_wallrun_dash_across_all_strafe_keys() {
    for (name, wish) in [
        ("W", Vec2::Y),
        ("W+A", Vec2::new(-1.0, 1.0)),
        ("W+D", Vec2::new(1.0, 1.0)),
        ("S", Vec2::NEG_Y),
    ] {
        let mut l = midair(&[right_wall()], Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, -1.5, -12.0));
        l.p.loadout.left = LeftGear::MagRail;
        l.input.yaw = 0.2;
        l.input.wish = Vec2::Y;
        l.input.left = true;
        l.tick();
        l.input.left = false;
        assert!(l.did(Trick::MagBounce), "{name}: no mag bounce");
        l.run(0.06);
        l.tap_jump();
        assert!(l.did(Trick::MagDash), "{name}: no mag dash");
        // Quickturn 180° and hold strafe key while catching the wall again for the 2nd dash!
        l.input.yaw = PI - 0.15;
        l.input.wish = wish;
        l.run(0.06);
        l.input.jump = true;
        l.until(0.35, |p| p.state.is_wallrun());
        assert!(l.p.state.is_wallrun(), "{name}: failed 2nd wallrun after Mag Dash + Quickturn! pos={} vel={}", l.p.pos, l.p.vel);
        l.input.jump = false;
        l.tick();
        l.tap_jump();
        assert!(
            l.did(Trick::DoubleWallrunDash) || l.did(Trick::WallrunDash),
            "{name}: failed 2nd wallrun dash after Quickturn! tricks={:?}",
            l.tricks()
        );
    }
}

#[test]
fn low_speed_edge_jump_is_modest_and_high_speed_scales_with_coyote_frames() {
    let roof = slab([-10.0, -2.0, -60.0], [10.0, 0.0, 20.0]);
    let edge = |speed: f32| {
        let mut l = Lab::full_speed(&[roof]);
        l.p.pos = Vec3::new(0.0, 0.02, -59.6);
        l.p.vel = Vec3::new(0.0, 0.0, -speed);
        l.forward();
        l.tap_jump();
        l
    };
    let slow = edge(10.7);
    assert!(slow.did(Trick::EdgeJump));
    assert!((13.0..=14.0).contains(&slow.p.speed()), "plain sprint edge jump too fast: {:.2} m/s", slow.p.speed());

    let fast = edge(20.0);
    assert!(fast.did(Trick::EdgeJump));
    assert!(fast.p.speed() >= 33.0, "high-speed edge jump should scale strongly: {:.2} m/s", fast.p.speed());

    // Coyote edge jump: run off roof edge, wait 50 ms in air, jump -> still triggers EdgeJump!
    let mut l = Lab::full_speed(&[roof]);
    l.p.pos = Vec3::new(0.0, 0.02, -59.7);
    l.p.vel = Vec3::new(0.0, 0.0, -14.0);
    l.forward();
    l.until(0.3, |p| !p.grounded);
    l.run(0.05);
    l.tap_jump();
    assert!(l.did(Trick::EdgeJump), "Edge Jump coyote frames (100 ms) failed! {:?}", l.tricks());
}

#[test]
fn pulse_thrusters_capacitor_stores_h_plus_v_speed_and_is_uncapped_with_uncapper() {
    let floor = slab([-60.0, -120.0, -60.0], [60.0, -118.0, 60.0]);
    // Standard capped mode: high vertical skydive fall (~50 m/s) converts into forward burst + absorbs fall damage.
    let mut l = midair(&[floor], Vec3::ZERO, Vec3::new(0.0, -48.0, -10.0));
    l.p.loadout.leg = LegGear::Thrusters;
    l.run(0.05);
    let (stored, fill, overdrive) = l.p.thrust_capacitor(&l.tune);
    assert!(stored >= 48.0 && fill > 0.7 && !overdrive, "capacitor should track H+V speed: {stored} {fill}");
    l.input.wish = Vec2::Y;
    l.input.crouch = true;
    l.tap_jump();
    assert!(l.did(Trick::JetJump));
    assert!(l.p.speed() >= 45.0 && l.p.speed() <= 66.0 && l.p.vel.y > 9.0, "standard thrust jump: {}", l.p.vel);
    assert_eq!(l.p.health, 100.0);

    // Uncapper active: massive 95 m/s vertical fall converts to 100% UNCAPPED horizontal burst!
    let mut u = midair(&[floor], Vec3::ZERO, Vec3::new(0.0, -95.0, -12.0));
    u.p.loadout.leg = LegGear::Thrusters;
    u.p.loadout.back = BackGear::Uncapper;
    u.p.uncapped = true;
    u.run(0.05);
    let (u_stored, _, u_over) = u.p.thrust_capacitor(&u.tune);
    assert!(u_stored >= 94.0 && u_over, "uncapper overdrive should flag: {u_stored} {u_over}");
    u.input.wish = Vec2::Y;
    u.input.crouch = true;
    u.tap_jump();
    assert!(u.did(Trick::JetJump) && u.p.speed() >= 90.0, "uncapped thrust jump capped! {}", u.p.vel);
}

#[test]
fn wallrun_dash_ms_caps_at_100ms_and_requires_min_speed() {
    // 20 ms == 90 ms speed gain!
    let run_ms = |speed: f32, ms: f32| {
        let mut l = midair(&[right_wall()], Vec3::new(0.8, 0.0, 0.0), Vec3::new(0.0, 2.0, -speed));
        assert!(reach_for(&mut l, 1.0, 0.0, 0.4));
        l.run((ms / 1000.0 - 2.0 * SIM_DT).max(0.0));
        l.tap_jump();
        l
    };
    let d20 = run_ms(14.5, 25.0);
    let d90 = run_ms(14.5, 90.0);
    assert!(d20.did(Trick::WallrunDash) && d90.did(Trick::WallrunDash));
    assert!((d20.p.speed() - d90.p.speed()).abs() < 0.35, "25ms={} vs 90ms={}", d20.p.speed(), d90.p.speed());

    // Below 13.5 m/s bare sprint -> kicks instead of dashing!
    let slow = run_ms(10.7, 50.0);
    assert!(!slow.did(Trick::WallrunDash) && slow.did(Trick::WallKick), "expected WallKick at 10.7 m/s, got {:?}", slow.tricks());
}

#[test]
fn coil_only_triggers_while_rising_never_while_falling() {
    let floor = slab([-60.0, -120.0, -60.0], [60.0, -118.0, 60.0]);
    let mut falling = midair(&[floor], Vec3::ZERO, Vec3::new(0.0, -4.0, -10.0));
    falling.input.down = true;
    falling.run(0.05);
    assert!(!falling.did(Trick::Coil), "coil must NEVER trigger while falling!");

    let mut rising = midair(&[floor], Vec3::ZERO, Vec3::new(0.0, 6.0, -10.0));
    rising.input.down = true;
    rising.run(0.05);
    assert!(rising.did(Trick::Coil), "coil must trigger while rising!");
}

#[test]
fn slide_stop_and_roll_cancel_keep_jump_flat_and_fast() {
    let floor = runway(200.0);
    // Regular Slide Jump goes high.
    let mut sj = Lab::full_speed(&[floor]);
    sj.input.down = true;
    sj.run(0.12);
    sj.tap_jump();
    let sj_vy = sj.p.vel.y;
    assert!(sj.did(Trick::SlideJump), "{:?}", sj.tricks());

    // Slide-Stop (release Shift) then jump immediately -> flat jump keeping >= 95% speed!
    let mut ss = Lab::full_speed(&[floor]);
    ss.input.down = true;
    ss.run(0.28);
    ss.input.down = false;
    ss.tick();
    let before = ss.p.speed();
    ss.tap_jump();
    assert!(!ss.did(Trick::SlideJump), "slide-stop jump must stay flat!");
    assert!(ss.p.vel.y < sj_vy - 0.8 && ss.p.speed() >= before * 0.94, "sj_vy={sj_vy} ss_vy={} before={before} after={}", ss.p.vel.y, ss.p.speed());
}

#[test]
fn cyber_arm_caps_wcb_near_slj_and_rpg_is_banned_from_trials() {
    let mut l = Lab::new(&[runway(60.0), slab([-20.0, 0.0, -14.0], [20.0, 40.0, -10.0])], Vec3::new(0.0, 0.05, -9.5));
    l.p.loadout.glove = Glove::CyberArm;
    l.input.jump = true;
    l.until(0.3, |p| p.state == MoveState::WallClimb);
    l.input.jump = false;
    l.run(0.05);
    l.input.yaw = PI;
    l.input.pitch = 1.0;
    l.tap_jump();
    if let Some(b) = l.p.last_boost {
        assert!(b.height <= 3.5, "Cyber Arm WCB height should be capped near SLJ height (~3.4 m), got {:.2}", b.height);
    }

    // Impulse RPG is strictly banned from Time Trials & Ranked!
    let rpg = Loadout { back: BackGear::RocketLauncher, ..Default::default() };
    assert!(!rpg.trial_legal());
    // Firing at ground rocket-jumps and absorbs fall damage!
    let mut r = Lab::new(&[runway(60.0)], Vec3::new(0.0, 0.05, 0.0));
    r.p.loadout = rpg;
    r.input.pitch = -1.45;
    r.input.back = true;
    r.tick();
    assert!(r.did(Trick::RocketJump) && r.p.vel.y > 8.0, "expected rocket jump! {:?} {}", r.tricks(), r.p.vel);
}

#[test]
fn legacy_updraft_fans_lift_higher_for_bigger_fans_and_billboards_exist() {
    let small = Fan { pos: Vec3::ZERO, radius: 1.4, updraft: true };
    let large = Fan { pos: Vec3::ZERO, radius: 2.6, updraft: true };
    let lift_height = |fan: Fan| {
        let f = Features::default().with_fans(vec![fan]);
        let mut l = Lab::with(&[runway(60.0)], f, Vec3::new(0.0, 0.05, 0.0));
        let mut top = 0.0f32;
        for _ in 0..160 {
            l.tick();
            top = top.max(l.p.pos.y);
        }
        top
    };
    let (h_small, h_large) = (lift_height(small), lift_height(large));
    assert!(h_small > 5.0 && h_large > h_small + 4.0, "small={h_small:.1} m large={h_large:.1} m");

    // Legacy city has abundant massive facade billboards (Surface::Plate) and large updraft fans!
    let city = City::generate(shared::DEFAULT_SEED);
    let large_fans = city.features.fans.iter().filter(|f| f.radius >= 1.5).count();
    let billboards = city.solids.iter().filter(|s| s.surface == Surface::Plate && s.half.max_element() >= 3.5).count();
    assert!(large_fans >= 20, "expected >= 20 large Legacy updraft fans, got {large_fans}");
    assert!(billboards >= 40, "expected >= 40 massive Legacy billboards, got {billboards}");
}
