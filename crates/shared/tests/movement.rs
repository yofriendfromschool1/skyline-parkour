//! Movement tests. Every one runs the real controller against real collision
//! geometry, one fixed tick at a time.

mod common;
use common::*;
use shared::glam::{Quat, Vec2, Vec3};
use shared::movement::*;
use shared::world::*;
use shared::SIM_DT;
use std::f32::consts::{FRAC_PI_2, PI};

#[test]
fn sprint_ramps_up_smoothly_and_stops_quickly() {
    let mut l = Lab::new(&[runway(200.0)], Vec3::new(0.0, 0.05, 5.0));
    l.forward();
    let to_six = l.until(2.0, |p| p.speed() > 6.0);
    assert!(to_six < 0.25, "sluggish start: {to_six}");
    let to_top = l.until(3.0, |p| p.speed() > 10.6);
    assert!((0.2..1.2).contains(&to_top), "ramp took {to_top}");
    l.run(1.0);
    assert!((l.p.speed() - 10.7).abs() < 0.05, "{}", l.p.speed());
    l.input.wish = Vec2::ZERO;
    assert!(l.until(1.0, |p| p.speed() < 0.1) < 0.4);
    assert_eq!(l.p.state, MoveState::Idle);
}

#[test]
fn carving_keeps_speed() {
    let mut l = Lab::full_speed(&[runway(200.0)]);
    let before = l.p.speed();
    for _ in 0..60 {
        l.input.yaw += 45f32.to_radians() / 60.0;
        l.tick();
    }
    assert!(l.p.speed() > before * 0.95, "{} -> {}", before, l.p.speed());
}

/// A runway that ends at z = -14, with more of it 4 m further on.
fn two_roofs() -> [Solid; 2] {
    [slab([-30.0, -2.0, -14.0], [30.0, 0.0, 10.0]), slab([-30.0, -2.0, -300.0], [30.0, 0.0, -18.0])]
}

fn jump_stats(long: bool, from: f32) -> (f32, f32) {
    let mut l = Lab::new(&two_roofs(), Vec3::new(0.0, 0.05, 5.0));
    l.forward().until(4.0, |p| p.pos.z < from);
    let z0 = l.p.pos.z;
    l.input.charge = long;
    l.input.jump = true;
    l.tick();
    l.input.jump = false;
    l.input.charge = false;
    let mut apex = 0f32;
    while !l.p.grounded {
        l.tick();
        apex = apex.max(l.p.pos.y);
    }
    (z0 - l.p.pos.z, apex)
}

#[test]
fn jump_arcs_match_design() {
    let (d, h) = jump_stats(false, -5.0);
    let (ed, eh) = jump_stats(false, -13.2);
    let (ld, lh) = jump_stats(true, -13.2);
    println!("jump {d:.2} m / {h:.2} m high, off the edge {ed:.2} m / {eh:.2} m, long jump {ld:.2} m / {lh:.2} m high");
    assert!((6.6..8.2).contains(&d), "sprint jump {d}");
    assert!((1.3..1.7).contains(&h), "sprint apex {h}");
    assert!((9.2..11.2).contains(&ed) && (eh - h).abs() < 0.1, "edge jump {ed} {eh}");
    assert!((16.0..19.0).contains(&ld) && lh > h, "long jump {ld} {lh}");
}

#[test]
fn arc_height_agrees_with_ballistics() {
    let t = Tuning::default();
    let expect = t.jump_vy * t.jump_vy / (2.0 * t.gravity_up);
    let (_, h) = jump_stats(false, -5.0);
    assert!((h - expect).abs() < 0.06, "{h} vs {expect}");
}

#[test]
fn coyote_time_and_jump_buffer() {
    // Coyote: jump pressed just after leaving the edge.
    let course = [slab([-5.0, -2.0, -10.0], [5.0, 0.0, 10.0]), slab([-5.0, -30.0, -60.0], [5.0, -20.0, -10.0])];
    let mut l = Lab::new(&course, Vec3::new(0.0, 0.05, 5.0));
    l.forward().until(4.0, |p| !p.grounded);
    l.run(0.07);
    l.input.jump = true;
    l.tick();
    assert!(l.p.vel.y > 7.0, "coyote jump refused: {}", l.p.vel.y);

    // Too late is too late.
    let mut l = Lab::new(&course, Vec3::new(0.0, 0.05, 5.0));
    l.forward().until(4.0, |p| !p.grounded);
    l.run(0.2);
    l.input.jump = true;
    l.tick();
    assert!(l.p.vel.y < 0.0);

    // Buffer: jump pressed shortly before touching down.
    let mut l = Lab::new(&[runway(50.0)], Vec3::new(0.0, 0.05, 0.0));
    l.tap_jump();
    l.until(1.0, |p| p.vel.y < 0.0 && p.pos.y < 0.6);
    l.input.jump = true;
    let mut again = false;
    for _ in 0..30 {
        l.tick();
        again |= l.p.vel.y > 7.0;
    }
    assert!(again, "buffered jump was dropped");
}

#[test]
fn a_long_jump_lands_fast_and_legs_bring_it_back_down() {
    let mut l = Lab::new(&two_roofs(), Vec3::new(0.0, 0.05, 5.0));
    l.forward().until(4.0, |p| p.pos.z < -13.2);
    l.input.charge = true;
    l.input.jump = true;
    l.tick();
    l.input.charge = false;
    l.input.jump = false;
    l.until(2.0, |p| p.grounded);
    assert!(l.p.speed() > 14.5, "momentum lost on landing: {}", l.p.speed());
    l.run(0.5);
    assert!((10.6..11.4).contains(&l.p.speed()), "still coasting: {}", l.p.speed());
}

#[test]
fn air_strafe_turns_without_losing_speed() {
    let mut l = Lab::full_speed(&[runway(300.0)]);
    l.tap_jump();
    let before = l.p.speed();
    l.input.wish = Vec2::X;
    for _ in 0..60 {
        l.input.yaw -= 1.2 * SIM_DT;
        l.tick();
    }
    assert!(l.p.speed() >= before - 0.01, "{before} -> {}", l.p.speed());
    assert!(l.p.speed() < before + 0.1, "strafing must not be unbounded");
    assert!(l.p.vel.x > 1.0, "strafe had no effect");
}

#[test]
fn vault_keeps_momentum() {
    for height in [0.6, 0.9, 1.2] {
        let ledge = slab([-5.0, 0.0, -20.6], [5.0, height, -20.0]);
        for (mode, name) in [(VaultMode::Monkey, Trick::Vault), (VaultMode::Speed, Trick::SpeedVault)] {
            let mut l = Lab::full_speed(&[runway(200.0), ledge]);
            l.p.vault_mode = mode;
            l.vaults = true;
            let before = l.p.speed();
            let t = l.until(3.0, |p| p.pos.z < -22.0);
            assert!(l.did(name), "no vault at {height}: {:?}", l.log);
            assert!(l.p.speed() >= before * 0.97, "h={height}: {before} -> {}", l.p.speed());
            assert!(t < 2.4, "h={height}: vault stalled, {t}s");
        }
    }
}

#[test]
fn steps_and_kerbs_do_not_interrupt_a_run() {
    let kerb = slab([-5.0, 0.0, -60.0], [5.0, 0.3, -20.0]);
    let mut l = Lab::full_speed(&[runway(200.0), kerb]);
    l.until(3.0, |p| p.pos.z < -24.0);
    assert!((l.p.pos.y - 0.3).abs() < 0.05, "{}", l.p.pos.y);
    assert!(l.p.speed() > 9.5);
}

#[test]
fn ledge_grab_pulls_up() {
    let block = slab([-5.0, 0.0, -30.0], [5.0, 2.9, -12.0]);
    let mut l = Lab::full_speed(&[runway(200.0), block]);
    l.input.jump = true;
    l.until(3.0, |p| p.grounded && p.pos.y > 2.8);
    assert!(l.did(Trick::Ledge));
}

#[test]
fn wall_climb_height() {
    let mut l = wall_lab();
    l.until(1.0, |p| p.state == MoveState::WallClimb);
    let y0 = l.p.pos.y;
    let mut peak = y0;
    for _ in 0..240 {
        l.tick();
        peak = peak.max(l.p.pos.y);
    }
    println!("wall climb gain {:.2} m", peak - y0);
    assert!((3.0..4.2).contains(&(peak - y0)), "{}", peak - y0);
    let climbs = l.log.iter().filter(|e| **e == MoveEvent::Trick(Trick::WallClimb)).count();
    assert!(climbs <= 2, "same wall climbed again without touching ground");
}

#[test]
fn facing_the_wall_gives_no_boost() {
    let mut l = wall_lab();
    l.until(1.0, |p| p.state == MoveState::WallClimb);
    l.run(0.4);
    l.tap_jump();
    assert!(!l.did(Trick::Wcb));
}

#[test]
fn double_climb_boost_scales_a_shaft() {
    // Two parallel walls, 3.4 m apart, and nothing to stand on between them.
    let walls = [
        runway(100.0),
        slab([-10.0, 0.0, -14.0], [10.0, 60.0, -10.0]),
        slab([-10.0, 0.0, -6.6], [10.0, 60.0, -1.6]),
    ];
    let mut l = Lab::new(&walls, Vec3::new(0.0, 0.05, -9.5));
    l.input.wish = Vec2::Y;
    l.input.jump = true;
    let (mut peak, mut wall) = (0f32, 0.0);
    for _ in 0..(6.0 / SIM_DT) as usize {
        // Boost off each wall about 60 ms after getting there.
        if l.p.state == MoveState::WallClimb && l.p.wcb_charges > 0 {
            l.input.jump = l.p.state_t > 0.05;
            (l.input.yaw, l.input.pitch) = (wall + PI, 1.0);
        } else if l.p.state == MoveState::Boost {
            wall = l.input.yaw;
        }
        l.tick();
        peak = peak.max(l.p.pos.y);
        if l.p.grounded && peak > 6.0 {
            break;
        }
    }
    println!("shaft: {peak:.1} m on two boosts and a climb");
    assert!(l.did(Trick::Wcb) && l.did(Trick::DoubleWcb));
    assert!((12.0..16.0).contains(&peak), "{peak}");
}

#[test]
fn wallrun_both_sides() {
    for right in [true, false] {
        let mut l = wallrun_lab(right);
        l.until(1.0, |p| p.state.is_wallrun());
        assert_eq!(l.p.state, if right { MoveState::WallrunR } else { MoveState::WallrunL });
        let (start, y0) = (l.p.pos, l.p.pos.y);
        l.input.yaw = 0.0;
        l.until(3.0, |p| !p.state.is_wallrun());
        let dist = start.z - l.p.pos.z;
        println!("wallrun {dist:.1} m, height change {:.1} m", l.p.pos.y - y0);
        assert!((12.0..16.0).contains(&dist), "{dist}");
        assert!((-3.0..1.5).contains(&(l.p.pos.y - y0)), "height change {}", l.p.pos.y - y0);
        // No re-attaching to the same facade.
        l.run(0.4);
        assert!(!l.p.state.is_wallrun());
    }
}

#[test]
fn wall_kick_launches_off_and_keeps_speed() {
    let mut l = wallrun_lab(true);
    l.until(1.0, |p| p.state.is_wallrun());
    l.input.yaw = 0.0;
    l.run(0.5);
    let before = l.p.speed();
    l.tap_jump();
    assert!(l.did(Trick::WallKick));
    assert!((-2.4..-1.5).contains(&l.p.vel.x), "looking along the wall it goes along the wall: {}", l.p.vel);
    assert!(l.p.vel.y > 6.5);
    assert!(l.p.speed() >= before);
}

#[test]
fn wallrun_corridor_chains_between_walls() {
    // 5 m wide canyon with no floor: only alternating wallruns get across.
    let course = [
        slab([-2.5, -2.0, 0.0], [2.5, 0.0, 14.0]),
        slab([2.5, -60.0, -60.0], [8.0, 30.0, 0.0]),
        slab([-8.0, -60.0, -60.0], [-2.5, 30.0, 0.0]),
        slab([-2.5, -4.0, -60.0], [2.5, -2.0, -31.0]),
        slab([-20.0, -4.0, -140.0], [20.0, -2.0, -60.0]),
    ];
    let mut l = Lab::new(&course, Vec3::new(1.0, 0.05, 12.0));
    l.forward().until(3.0, |p| p.pos.z < 1.2);
    l.input.yaw = -0.25;
    l.input.jump = true;
    let mut kicks = 0;
    for _ in 0..(8.0 / SIM_DT) as usize {
        if l.p.state.is_wallrun() && l.p.state_t > 0.9 && l.p.pos.z > -34.0 {
            // Over to the other wall: that is where to look, until the hands are on it.
            l.kick(if l.p.state == MoveState::WallrunR { 0.5 } else { -0.5 });
            l.input.jump = true;
            kicks += 1;
        }
        l.tick();
        if l.p.state.is_wallrun() && l.p.state_t < 0.1 {
            l.input.yaw = 0.0;
        }
        if l.p.pos.z < -31.0 && l.p.grounded {
            break;
        }
    }
    assert!(l.p.grounded && l.p.pos.y > -3.0, "fell: {} {:?}", l.p.pos, l.p.state);
    assert!(kicks >= 1);
    assert!(l.p.left_wallrun_used || l.tricks().iter().filter(|t| **t == Trick::Wallrun).count() <= 2);
}

#[test]
fn slide_goes_under_pipes_and_speeds_up_downhill() {
    let pipe = slab([-5.0, 1.05, -22.0], [5.0, 3.0, -20.0]);
    let mut l = Lab::full_speed(&[runway(200.0), pipe]);
    l.until(3.0, |p| p.pos.z < -17.0);
    l.input.down = true;
    l.until(2.0, |p| p.pos.z < -23.0);
    assert!(l.did(Trick::Slide));

    // Standing up under the pipe is refused.
    let low = slab([-5.0, 1.05, -80.0], [5.0, 3.0, -20.0]);
    let mut l = Lab::full_speed(&[runway(200.0), low]);
    l.until(3.0, |p| p.pos.z < -17.0);
    l.input.down = true;
    l.until(2.0, |p| p.pos.z < -21.0);
    l.input.down = false;
    l.run(0.5);
    assert!(l.p.capsule().height < 1.0);

    // 20 degree ramp.
    let a = 20f32.to_radians();
    let ramp = Solid::block(Vec3::new(0.0, -10.0, -30.0), Vec3::new(10.0, 1.0, 40.0), Surface::Concrete, Role::Route)
        .rotated(Quat::from_rotation_x(-a));
    let mut l = Lab::new(&[ramp], Vec3::new(0.0, -10.0 + 1.0 / a.cos() + 28.0 * a.tan() + 0.1, -2.0));
    l.forward().run(0.9);
    let v0 = l.p.vel.length();
    l.input.down = true;
    l.run(1.0);
    assert_eq!(l.p.state, MoveState::Slide);
    assert!(l.p.vel.length() > v0 + 3.0, "{v0} -> {}", l.p.vel.length());
}

/// Run off a ledge of height `h`; optionally press Down `lead` seconds before impact.
fn drop_from(h: f32, lead: Option<f32>, mat: bool) -> (Lab, f32) {
    let course = [slab([-5.0, -5.0, -10.0], [5.0, h, 10.0]), slab([-50.0, -5.0, -200.0], [50.0, 0.0, -10.0])];
    let mats = if mat { vec![LandingMat { pos: Vec3::new(0.0, 0.0, -40.0), half: Vec2::new(20.0, 30.0) }] } else { vec![] };
    let mut l = Lab::with(&course, Features::new(vec![], mats, vec![]), Vec3::new(0.0, h + 0.05, 8.0));
    l.forward().until(4.0, |p| !p.grounded);
    let before = l.p.speed();
    let tune = l.tune;
    l.until(8.0, |p| {
        let left = p.pos.y;
        p.grounded || lead.is_some_and(|lead| left / -p.vel.y.min(-0.1) < lead && tune.lethal_impact > 0.0)
    });
    if lead.is_some() {
        l.input.down = true;
        l.until(1.0, |p| p.grounded);
    }
    l.run(0.15);
    (l, before)
}

#[test]
fn roll_cancels_damage_and_keeps_speed() {
    let (l, before) = drop_from(12.0, Some(0.15), false);
    assert!(l.did(Trick::Roll), "{:?}", l.log);
    assert_eq!(l.p.health, 100.0);
    assert!(l.p.speed() >= before, "{before} -> {}", l.p.speed());
}

#[test]
fn missed_roll_staggers() {
    let (l, before) = drop_from(20.0, None, false);
    assert_eq!(l.p.state, MoveState::Stagger);
    assert!(l.p.health < 80.0 && l.p.health > 0.0, "{}", l.p.health);
    assert!(l.p.speed() < before * 0.4);
}

#[test]
fn roll_pressed_just_after_touchdown_still_counts() {
    let (mut l, _) = drop_from(20.0, None, false);
    assert!(!l.did(Trick::Roll));
    let unrolled = l.p.health;
    // Same drop, Down 50 ms after impact.
    let course = [slab([-5.0, -30.0, -10.0], [5.0, 0.0, 10.0]), slab([-50.0, -30.0, -200.0], [50.0, -20.0, -10.0])];
    l = Lab::new(&course, Vec3::new(0.0, 0.05, 8.0));
    l.forward().until(4.0, |p| !p.grounded);
    l.until(3.0, |p| p.grounded);
    l.run(0.05);
    l.input.down = true;
    l.run(0.1);
    // Better than none, worse than in time.
    assert!(l.did(Trick::Roll) && l.p.health > unrolled + 5.0 && l.p.health < 95.0, "{} {unrolled}", l.p.health);
}

#[test]
fn holding_down_all_the_way_is_not_a_roll() {
    let (l, _) = drop_from(16.0, Some(0.9), false);
    assert!(!l.did(Trick::Roll));
    assert!(l.p.health < 100.0);
}

#[test]
fn lethal_drop_respawns_on_last_safe_roof() {
    let (mut l, _) = drop_from(34.0, None, false);
    assert!(l.log.contains(&MoveEvent::Died));
    assert_eq!(l.p.state, MoveState::Dead);
    l.input = MoveInput::default();
    l.run(1.6);
    assert!(l.log.contains(&MoveEvent::Respawned));
    assert_eq!(l.p.health, 100.0);
    assert!(l.p.pos.y > 33.5, "{}", l.p.pos);
}

#[test]
fn landing_mat_makes_any_drop_safe() {
    let (l, _) = drop_from(60.0, None, true);
    assert_eq!(l.p.health, 100.0);
    assert!(l.log.contains(&MoveEvent::MatLanding));
}

#[test]
fn springboard_reaches_design_height() {
    let pad = Pad { pos: Vec3::new(0.0, 0.0, -5.0), radius: 1.2, launch: Vec3::new(0.0, 18.0, 0.0) };
    let mut l = Lab::with(&[runway(100.0)], Features::new(vec![pad], vec![], vec![]), Vec3::new(0.0, 0.05, 5.0));
    l.forward().until(3.0, |p| p.vel.y > 10.0);
    let mut peak = 0f32;
    l.until(3.0, |p| {
        peak = peak.max(p.pos.y);
        p.vel.y < 0.0
    });
    assert!((peak - 8.1).abs() < 0.3, "{peak}");
    assert!(l.p.speed() > 7.0, "forward speed lost");
}

#[test]
fn zipline_carries_and_releases() {
    let zip = Zipline { a: Vec3::new(0.0, 2.6, -8.0), b: Vec3::new(0.0, -14.0, -90.0) };
    let course = [slab([-5.0, -2.0, -9.0], [5.0, 0.0, 10.0]), slab([-9.0, -20.0, -130.0], [9.0, -18.0, -80.0])];
    let mut l = Lab::with(&course, Features::new(vec![], vec![], vec![zip]), Vec3::new(0.0, 0.05, 6.0));
    l.forward().until(3.0, |p| p.pos.z < -5.5);
    l.tap_jump();
    l.until(2.0, |p| p.state == MoveState::Zipline);
    l.until(8.0, |p| p.state != MoveState::Zipline);
    assert!(l.p.pos.z < -84.0, "fell off early at {}", l.p.pos);
    l.until(3.0, |p| p.grounded);
    assert_eq!(l.p.health, 100.0);
}

#[test]
fn flow_rewards_variety_and_decays() {
    let solids = [runway(900.0), slab([-5.0, 0.0, -20.6], [5.0, 1.0, -20.0]), slab([-5.0, 0.0, -60.6], [5.0, 1.0, -60.0])];
    let mut l = Lab::full_speed(&solids);
    l.vaults = true;
    l.until(3.0, |p| p.pos.z < -22.0 && p.grounded);
    l.input.down = true;
    l.tick();
    l.run(0.3);
    l.input.jump = true;
    l.tick();
    l.input = MoveInput { wish: Vec2::Y, ..Default::default() };
    assert!(l.did(Trick::SlideJump) && l.did(Trick::Vault) && l.did(Trick::Slide));
    assert!(l.p.flow.meter > 30.0 && l.p.flow.chain >= 3);
    l.until(18.0, |p| p.flow.chain == 0);
    assert_eq!(l.p.flow.chain, 0);
}

#[test]
fn no_wall_clipping_at_any_speed_or_angle() {
    // `Lab::tick` asserts zero penetration, so this only has to be nasty.
    let mut solids = vec![runway(60.0)];
    for i in 0..14 {
        let a = i as f32 * 0.9;
        let c = Vec3::new(a.sin() * (4.0 + i as f32), 2.0, -10.0 - a.cos() * 9.0);
        solids.push(
            Solid::block(c, Vec3::new(1.6, 2.5 + (i % 3) as f32, 0.15), Surface::Concrete, Role::Prop)
                .rotated(Quat::from_rotation_y(a * 1.7)),
        );
    }
    solids.push(slab([-31.0, 0.0, -61.0], [31.0, 30.0, -60.0]));
    solids.push(slab([-31.0, 0.0, -61.0], [-30.0, 30.0, 11.0]));
    solids.push(slab([30.0, 0.0, -61.0], [31.0, 30.0, 11.0]));
    solids.push(slab([-31.0, 0.0, 10.0], [31.0, 30.0, 11.0]));
    let mut rng = shared::rng::Rng::new(99);
    for run in 0..12 {
        let mut l = Lab::new(&solids, Vec3::new(0.0, 0.05, 2.0));
        for _ in 0..80 {
            l.input = MoveInput {
                wish: Vec2::new(rng.range(-0.6, 0.6), 1.0),
                yaw: rng.range(-PI, PI),
                pitch: 0.2,
                jump: rng.chance(0.6),
                down: rng.chance(0.3),
                crouch: rng.chance(0.1),
                ..Default::default()
            };
            if rng.chance(0.15) {
                l.p.vel += look_flat(l.input.yaw) * 45.0;
            }
            l.run(0.1);
        }
        assert!(l.p.pos.y > -1.0 && l.p.pos.x.abs() < 31.0 && l.p.pos.z > -61.0, "run {run} escaped to {}", l.p.pos);
    }
}

#[test]
fn same_input_same_result() {
    let run = || {
        let mut l = wallrun_lab(true);
        l.run(2.0);
        (l.p.pos, l.p.vel)
    };
    assert_eq!(run(), run());
}

#[test]
fn rotate_helpers_agree_with_camera_convention() {
    assert!(look_flat(0.0).abs_diff_eq(Vec3::NEG_Z, 1e-6));
    assert!(look_flat(FRAC_PI_2).abs_diff_eq(Vec3::NEG_X, 1e-6));
    for y in [-3.0, -1.0, 0.0, 0.5, 2.0] {
        assert!((yaw_of(look_flat(y)) - y).abs() < 1e-5);
    }
}

// --- advanced techniques -----------------------------------------------------

#[test]
fn coil_lifts_the_feet_without_moving_the_head() {
    let run = |coil: bool| {
        let mut l = Lab::full_speed(&[runway(200.0)]);
        l.tap_jump();
        l.run(0.15);
        l.input.down = coil;
        let (mut feet, mut head) = (0f32, 0f32);
        while !l.p.grounded {
            l.tick();
            feet = feet.max(l.p.pos.y);
            head = head.max(l.p.pos.y + l.p.capsule().height);
        }
        (feet, head, l)
    };
    let (feet, head, plain) = run(false);
    let (cfeet, chead, coiled) = run(true);
    println!("feet clear {feet:.2} m, coiled {cfeet:.2} m");
    assert!(coiled.did(Trick::Coil) && !plain.did(Trick::Coil));
    assert!((cfeet - feet - TUCK).abs() < 0.05);
    assert!((head - chead).abs() < 0.05);
    // Held through the landing it becomes a slide.
    assert!(coiled.did(Trick::Slide));
}

#[test]
fn coil_is_once_per_jump_and_cannot_unfold_into_a_floor() {
    let mut l = Lab::full_speed(&[runway(200.0)]);
    l.tap_jump();
    for _ in 0..4 {
        l.input.down = true;
        l.run(0.05);
        l.input.down = false;
        l.run(0.05);
    }
    l.until(1.0, |p| p.grounded);
    assert_eq!(l.tricks().iter().filter(|t| **t == Trick::Coil).count(), 1);
}

/// Wallrun on the right, then exit after `hold` seconds looking `away` from it.
fn dash_after(hold: f32, away: f32, prepare: impl Fn(&mut Lab)) -> (Lab, f32, f32) {
    let mut l = wallrun_lab(true);
    prepare(&mut l);
    l.until(2.0, |p| p.state.is_wallrun());
    l.input.yaw = 0.0;
    l.run(hold);
    let before = l.p.speed();
    l.kick(away);
    let after = l.p.speed();
    (l, before, after)
}

#[test]
fn a_wallrun_dash_needs_the_window_and_nothing_else() {
    // Turned out a little, or looking straight along the wall.
    for away in [0.45, 0.0] {
        let (l, before, after) = dash_after(0.06, away, |l| l.p.vel.z = -16.5);
        println!("wallrun dash {before:.1} -> {after:.1} m/s");
        assert!(l.did(Trick::WallrunDash) && !l.did(Trick::WallKick));
        assert!((2.5..=4.5).contains(&(after - before)), "{before} -> {after}");
        assert!(l.p.vel.y < 4.5, "a dash is flat, not a jump");
        assert!(l.p.vel.x < if away > 0.0 { -5.0 } else { -1.5 }, "must leave the wall");
    }
    // Too late: an ordinary kick, up and off.
    let (l, before, after) = dash_after(0.95, 0.45, |_| ());
    assert!(l.did(Trick::WallKick) && !l.did(Trick::WallrunDash));
    assert!(after - before < 2.6 && l.p.vel.y > 7.0, "kick gained {}", after - before);
}

#[test]
fn drop_dash_turns_the_fall_into_speed() {
    // Launch pad 9 m above the wall's lower part: fall first, then connect.
    let wall = slab([1.6, -60.0, -120.0], [5.0, 30.0, -10.0]);
    let floor = slab([-10.0, -2.0, -6.0], [10.0, 0.0, 14.0]);
    let mut l = Lab::new(&[wall, floor], Vec3::new(0.6, 0.05, -5.3));
    l.input.wish = Vec2::Y;
    l.input.charge = true;
    l.tap_jump();
    l.input.charge = false;
    assert!(l.did(Trick::LongJump));
    // Stay off the wall until falling near the cutoff.
    l.until(3.0, |p| p.vel.y < -11.0);
    l.input.yaw = -0.2;
    l.input.jump = true;
    l.until(1.0, |p| p.state.is_wallrun());
    l.input.yaw = 0.0;
    l.run(0.06);
    let before = l.p.speed();
    l.kick(0.45);
    let after = l.p.speed();
    println!("drop dash {before:.1} -> {after:.1} m/s");
    assert!(l.did(Trick::DropDash), "{:?}", l.tricks());
    let (_, b, a) = dash_after(0.06, 0.45, |_| ());
    assert!(after - before > (a - b) + 1.0, "no better than a plain dash: {} vs {}", after - before, a - b);
}

#[test]
fn falling_past_the_cutoff_cannot_start_a_wallrun() {
    let wall = slab([1.6, -90.0, -160.0], [5.0, 30.0, -10.0]);
    let floor = slab([-10.0, -2.0, -6.0], [10.0, 0.0, 14.0]);
    let mut l = Lab::new(&[wall, floor], Vec3::new(0.6, 0.05, -4.0));
    l.input.wish = Vec2::Y;
    l.input.charge = true;
    l.tap_jump();
    l.until(3.0, |p| p.vel.y < -16.0);
    l.input.yaw = -0.2;
    l.input.jump = true;
    l.run(0.2);
    assert!(!l.did(Trick::Wallrun));
}

#[test]
fn coil_dash_beats_a_plain_dash() {
    // Hop, coil, land, long jump out of it, wallrun, dash.
    let wall = slab([1.6, -40.0, -120.0], [5.0, 30.0, -6.0]);
    let floor = slab([-10.0, -2.0, -6.0], [10.0, 0.0, 40.0]);
    let pit = slab([-50.0, -42.0, -160.0], [50.0, -40.0, 20.0]);
    let mut l = Lab::new(&[wall, floor, pit], Vec3::new(0.0, 0.05, 30.0));
    l.forward().run(2.0);
    l.tap_jump();
    l.run(0.3);
    l.input.down = true;
    l.run(0.1);
    l.input.down = false;
    l.until(1.0, |p| p.grounded);
    assert!(l.did(Trick::Coil));
    l.until(3.0, |p| p.pos.z < -4.6);
    l.input.charge = true;
    l.input.yaw = -0.1;
    l.tap_jump();
    l.input.charge = false;
    assert!(l.did(Trick::LongJump), "{:?}", l.tricks());
    l.input.jump = true;
    l.until(2.0, |p| p.state.is_wallrun());
    l.input.yaw = 0.0;
    l.run(0.06);
    let before = l.p.speed();
    l.kick(0.45);
    println!("coil dash {before:.1} -> {:.1} m/s", l.p.speed());
    assert!(l.did(Trick::CoilDash), "{:?}", l.tricks());
    assert!(l.p.speed() > 20.0);
}

#[test]
fn springboard_dash_trades_height_for_distance() {
    let run = |charge: bool| {
        let pad = Pad { pos: Vec3::new(0.0, 0.0, -5.0), radius: 1.2, launch: Vec3::new(0.0, 18.0, 0.0) };
        let mut l = Lab::with(&[runway(200.0)], Features::new(vec![pad], vec![], vec![]), Vec3::new(0.0, 0.05, 5.0));
        l.forward().until(3.0, |p| p.pos.z < -1.0);
        l.input.charge = charge;
        l.until(3.0, |p| p.vel.y > 6.0);
        l
    };
    let (up, out) = (run(false), run(true));
    println!("springboard {:.1} m/s, dash {:.1} m/s", up.p.speed(), out.p.speed());
    assert!(up.did(Trick::Springboard) && out.did(Trick::SpringboardDash));
    assert!(out.p.speed() > up.p.speed() + 5.0 && out.p.vel.y < up.p.vel.y * 0.65);
}

#[test]
fn crouching_away_from_edges_never_drops_down() {
    // Backing toward an edge without Down pressed near it does nothing either.
    let mut l = Lab::new(&[slab([-12.0, 0.0, -80.0], [0.0, 20.0, 80.0])], Vec3::new(-6.0, 20.05, 0.0));
    l.input.yaw = FRAC_PI_2;
    l.input.down = true;
    l.run(0.4);
    l.input.wish = Vec2::new(0.0, -1.0);
    l.until(4.0, |p| !p.grounded);
    assert!(!l.did(Trick::Dropdown), "{:?}", l.tricks());
}

#[test]
fn double_wallrun_works_once_per_side() {
    let mut l = wallrun_lab(true);
    l.until(2.0, |p| p.state == MoveState::WallrunR);
    l.input.yaw = 0.0;
    l.run(0.4);
    let speed = l.p.speed();
    let flip = |l: &mut Lab, yaw: f32| {
        l.input.yaw = yaw;
        l.input.quickturn = true;
        l.tick();
        l.input.quickturn = false;
    };
    flip(&mut l, PI);
    assert_eq!(l.p.state, MoveState::WallrunL, "quickturn swaps the wall to the other side");
    assert!(l.p.vel.z > speed * 0.95, "{}", l.p.vel);
    // Both sides of this wall are used now.
    l.run(0.4);
    flip(&mut l, 0.0);
    l.run(0.4);
    assert!(!l.p.state.is_wallrun(), "endless back and forth on one wall");
    assert_eq!(l.tricks().iter().filter(|t| **t == Trick::DoubleWallrun).count(), 1);
}

#[test]
fn landing_frees_both_wallrun_sides() {
    let wall = slab([1.6, 0.0, -300.0], [5.0, 30.0, 0.0]);
    let mut l = Lab::new(&[runway(300.0), wall], Vec3::new(0.0, 0.05, 6.0));
    l.forward().run(1.0);
    let mut runs = 0;
    for _ in 0..3 {
        l.input.yaw = -0.15;
        l.tap_jump();
        l.input.jump = true;
        l.until(2.0, |p| p.state.is_wallrun());
        runs += 1;
        l.input.yaw = 0.0;
        l.input.jump = false;
        l.until(4.0, |p| p.grounded);
        l.run(0.1);
    }
    assert_eq!(runs, 3);
}

#[test]
fn a_speed_vault_leads_into_a_slide() {
    let rail = slab([-5.0, 0.0, -20.4], [5.0, 0.9, -20.0]);
    let mut l = Lab::full_speed(&[runway(200.0), rail]);
    l.p.vault_mode = VaultMode::Speed;
    let before = l.p.speed();
    l.vaults = true;
    l.until(3.0, |p| p.state == MoveState::Vault);
    l.input.down = true;
    l.until(1.0, |p| p.state == MoveState::Slide);
    println!("speed vault into slide {before:.1} -> {:.1} m/s", l.p.speed());
    assert!(l.did(Trick::SpeedVault) && l.did(Trick::Slide));
    // Nothing from the vault, only what any slide begins with.
    assert!((1.0..3.0).contains(&(l.p.speed() - before)), "{before} {}", l.p.speed());
}

#[test]
fn a_very_fast_slide_is_not_cut_down_to_size() {
    let mut l = Lab::full_speed(&[runway(400.0)]);
    l.p.vel = Vec3::NEG_Z * 34.0;
    l.input.down = true;
    l.run(0.3);
    assert!(l.p.speed() > 32.0, "{}", l.p.speed());
}

#[test]
fn repeating_charged_jumps_is_not_a_speed_exploit() {
    let mut l = Lab::full_speed(&[runway(900.0)]);
    l.input.charge = true;
    for _ in 0..12 {
        l.until(2.0, |p| p.grounded);
        l.tap_jump();
    }
    assert!(l.p.speed() < 12.0, "{}", l.p.speed());
}

#[test]
fn sprint_is_always_on_and_charge_changes_nothing_about_running() {
    let top = |f: fn(&mut MoveInput)| {
        let mut l = Lab::full_speed(&[runway(900.0)]);
        f(&mut l.input);
        l.run(2.0);
        l.p.speed()
    };
    let plain = top(|_| ());
    assert!((plain - Tuning::default().run_speed).abs() < 0.05, "{plain}");
    assert_eq!(top(|i| i.charge = true), plain, "Charge is not a sprint key");
    assert!((top(|i| i.walk = true) - 3.4).abs() < 0.05);
}

/// Each key does its own job and none of the others'.
#[test]
fn down_crouch_and_charge_never_share_a_job() {
    // Falling 20 m: only Down rolls.
    let land = |f: fn(&mut MoveInput)| {
        let course = [slab([-5.0, -5.0, -10.0], [5.0, 20.0, 10.0]), slab([-50.0, -5.0, -200.0], [50.0, 0.0, -10.0])];
        let mut l = Lab::new(&course, Vec3::new(0.0, 20.05, 8.0));
        l.forward().until(4.0, |p| !p.grounded);
        l.until(4.0, |p| p.pos.y < 2.0);
        f(&mut l.input);
        l.until(1.0, |p| p.grounded);
        l.run(0.2);
        (l.did(Trick::Roll), l.did(Trick::Coil), l.p.health == 100.0)
    };
    assert_eq!(land(|i| i.down = true), (true, false, true), "a roll, and not a coil on the way");
    assert_eq!(land(|i| i.crouch = true), (false, false, false));
    assert_eq!(land(|i| i.charge = true), (false, false, false));
    // In the air: only Down coils, and Crouch dives.
    let air = |f: fn(&mut MoveInput)| {
        let mut l = Lab::full_speed(&[runway(200.0)]);
        l.tap_jump();
        l.run(0.1);
        f(&mut l.input);
        l.tick();
        l.p.state
    };
    assert_eq!(air(|i| i.down = true), MoveState::Coil);
    assert_eq!(air(|i| i.crouch = true), MoveState::Dive);
    assert_eq!(air(|i| i.charge = true), MoveState::Air);
    // Running: Down slides, Crouch crouches and slows to a crawl, Charge runs on.
    let run = |f: fn(&mut MoveInput)| {
        let mut l = Lab::full_speed(&[runway(200.0)]);
        f(&mut l.input);
        l.run(0.5);
        (l.p.state, l.p.speed())
    };
    let (slide, crouch, charge) = (run(|i| i.down = true), run(|i| i.crouch = true), run(|i| i.charge = true));
    assert!(slide.0 == MoveState::Slide && slide.1 > 10.0, "{slide:?}");
    assert!(crouch.0 == MoveState::Crouch && crouch.1 < 4.0, "{crouch:?}");
    assert!(charge.0 == MoveState::Run && charge.1 > 10.0, "{charge:?}");
    // Standing at a roof edge: only Down goes over it.
    let edge = |f: fn(&mut MoveInput)| {
        let mut l = Lab::new(&[slab([-12.0, 0.0, -80.0], [0.0, 20.0, 80.0])], Vec3::new(-0.6, 20.05, 0.0));
        f(&mut l.input);
        l.run(0.1);
        l.p.state
    };
    assert_eq!(edge(|i| i.down = true), MoveState::Dropdown);
    assert_eq!(edge(|i| i.crouch = true), MoveState::Crouch);
    assert_eq!(edge(|i| i.charge = true), MoveState::Idle);
}

#[test]
fn combos_bank_their_score_when_they_end() {
    let mut l = Lab::full_speed(&[runway(900.0)]);
    l.input.charge = true;
    l.tap_jump();
    l.input.charge = false;
    l.until(12.0, |p| p.flow.chain == 0);
    let banked = l.log.iter().find_map(|e| if let MoveEvent::Banked { score, chain } = e { Some((*score, *chain)) } else { None });
    let (score, chain) = banked.expect("nothing banked");
    assert!((score - 12.0).abs() < 0.01 && chain == 1, "the first move is worth just itself, got {score}");
}
