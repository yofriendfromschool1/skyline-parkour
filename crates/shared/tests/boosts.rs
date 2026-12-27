//! Climb boosts, the way they have to feel: no movement keys needed, straight up,
//! and never flung along the wall.

mod common;
use common::*;
use shared::SIM_DT;
use shared::glam::{Vec2, Vec3};
use shared::loadout::*;
use shared::movement::*;
use std::f32::consts::{FRAC_PI_2, PI};

const UP: f32 = 1.05;

/// Standing at the foot of a wall 90 m high, facing it. The wall runs along X.
fn at_wall(glove: Glove) -> Lab {
    let mut l = Lab::new(&[runway(200.0), slab([-60.0, 0.0, -14.0], [60.0, 90.0, -10.0])], Vec3::new(0.0, 0.05, -9.5));
    l.p.loadout.glove = glove;
    l
}

/// Face the wall and press Up until the hands are on.
fn grab(l: &mut Lab) {
    l.input.jump = false;
    (l.input.yaw, l.input.pitch) = (0.0, 0.0);
    l.tick();
    l.input.jump = true;
    l.until(0.3, |p| p.state == MoveState::WallClimb);
    l.input.jump = false;
}

/// Flick up and round to `yaw`, and press Up again `held` seconds after the grab.
fn flick(l: &mut Lab, yaw: f32, held: f32) {
    let ticks = (held / SIM_DT).round() as usize;
    for k in 1..ticks {
        let t = k as f32 / (ticks - 1) as f32;
        (l.input.yaw, l.input.pitch) = (yaw * t, UP * t);
        l.tick();
    }
    (l.input.yaw, l.input.pitch, l.input.jump) = (yaw, UP, true);
    l.tick();
    l.input.jump = false;
}

/// Follow it to the top: height gained, furthest along the wall, furthest from it.
fn rise(l: &mut Lab, from: Vec3) -> (f32, f32, f32) {
    let (mut up, mut side, mut out) = (0f32, 0f32, 0f32);
    while l.p.vel.y > 0.0 {
        l.tick();
        up = up.max(l.p.pos.y - from.y);
        side = side.max((l.p.pos.x - from.x).abs());
        out = out.max(l.p.pos.z - from.z);
    }
    (up, side, out)
}

#[test]
fn a_boost_needs_no_movement_keys_and_goes_straight_up() {
    println!("gloves                  turned   up      along   off the wall");
    for (glove, least) in [(Glove::Runner, 5.1), (Glove::Radiant, 11.0)] {
        // Left, right, half round and all the way.
        for yaw in [FRAC_PI_2, -FRAC_PI_2, 1.2, -2.4, PI] {
            let mut l = at_wall(glove);
            assert_eq!(l.input.wish, Vec2::ZERO);
            grab(&mut l);
            let from = l.p.pos;
            flick(&mut l, yaw, 0.066);
            assert_eq!(l.input.wish, Vec2::ZERO);
            assert!(l.did(Trick::Wcb), "no boost turned {yaw}: {:?}", l.tricks());
            let flat = Vec2::new(l.p.vel.x, l.p.vel.z);
            // A tiny peel-off, straight away from the wall and never along the view.
            assert_eq!(flat.x, 0.0, "launched along the wall: {flat}");
            assert!((1.2..=1.8).contains(&flat.y), "peeled off at {flat}");
            assert!(l.p.vel.y > flat.length() * 9.0, "it has to go up: {}", l.p.vel);
            let (up, side, out) = rise(&mut l, from);
            println!("{:<22} {:>5.0} deg  {up:.2} m  {side:.2} m  {out:.2} m", glove.name(), yaw.to_degrees());
            assert!(up >= least, "{} gave {up:.2} m", glove.name());
            assert_eq!(side, 0.0, "drifted {side:.2} m along the wall");
            assert!(out < 0.7, "drifted {out:.2} m off the wall");
        }
    }
}

#[test]
fn forward_held_through_the_flick_does_not_fling_either() {
    // Most people never let go of W. It points wherever the view does.
    for yaw in [FRAC_PI_2, -FRAC_PI_2, 1.2, -1.9] {
        let mut l = at_wall(Glove::Runner);
        l.input.wish = Vec2::Y;
        grab(&mut l);
        let from = l.p.pos;
        flick(&mut l, yaw, 0.066);
        let (up, side, out) = rise(&mut l, from);
        println!("W held, turned {:.0}: {up:.2} m up, {side:.2} m along, {out:.2} m out {:?}", yaw.to_degrees(), l.tricks());
        assert!(up >= 5.1 && side < 2.0 && out < 2.6);
    }
}

#[test]
fn strafing_steers_along_the_wall_on_purpose() {
    for (key, dir) in [(1.0, -1.0), (-1.0, 1.0)] {
        // Looking away from the wall, D is toward -X.
        let mut l = at_wall(Glove::Runner);
        grab(&mut l);
        let from = l.p.pos;
        l.input.wish = Vec2::X * key;
        flick(&mut l, PI, 0.066);
        assert!(l.did(Trick::Wcb), "{:?}", l.tricks());
        let (up, ..) = rise(&mut l, from);
        let moved = (l.p.pos.x - from.x) * dir;
        println!("strafing {key}: {moved:.1} m that way, {up:.1} m up");
        assert!(moved > 2.5 && up >= 5.1);
    }
}

/// Two boosts off one flat wall with nothing but the mouse and Up: the second
/// `wait` seconds after the first. Returns the height reached and the drift.
fn double(glove: Glove, wait: f32) -> (Lab, f32, f32) {
    let mut l = at_wall(glove);
    let from = l.p.pos;
    grab(&mut l);
    flick(&mut l, FRAC_PI_2, 0.066);
    l.run(wait);
    grab(&mut l);
    flick(&mut l, -FRAC_PI_2, 0.066);
    let (up, side, _) = rise(&mut l, from);
    (l, up, side)
}

#[test]
fn two_boosts_off_one_wall_hands_free() {
    for (glove, least) in [(Glove::Runner, 9.8), (Glove::Radiant, 21.0)] {
        for wait in [0.08, 0.2, 0.35] {
            let (l, up, side) = double(glove, wait);
            println!("{}: double boost, {wait} s apart: {up:.1} m up, {side:.2} m along", glove.name());
            assert!(l.did(Trick::Wcb) && l.did(Trick::DoubleWcb), "{wait} s: {:?}", l.tricks());
            assert_eq!(l.p.wcb_charges, 0);
            // Rushed or not: what is left of the first is there to build on.
            assert!(up > least, "{up}");
            assert!(side < 2.0);
        }
    }
}

#[test]
fn a_wall_jump_is_still_in_reach_after_a_boost() {
    for yaw in [FRAC_PI_2, -FRAC_PI_2, PI] {
        let mut l = at_wall(Glove::Runner);
        grab(&mut l);
        flick(&mut l, yaw, 0.066);
        l.run(0.3);
        // Back to the wall, charge, Up, no direction: straight up again.
        l.input.yaw = PI;
        let before = l.p.vel.y;
        l.input.charge = true;
        l.tap_jump();
        assert!(l.did(Trick::Slj), "turned {yaw}: {:?} at {}", l.tricks(), l.p.pos);
        assert!(l.p.vel.y > before + 2.0 && l.p.speed() < 0.01);
    }
}

#[test]
fn every_glove_tier_is_unmistakably_better() {
    // Metres from the grab to the top of one crisp boost, standing start, no keys;
    // and how fast the climb itself sets off.
    let mut last = (0.0, 0.0);
    for glove in &Glove::ALL[..14] {
        let mut l = at_wall(*glove);
        grab(&mut l);
        let (from, start) = (l.p.pos, l.p.vel.y);
        flick(&mut l, PI, 0.066);
        let (up, ..) = rise(&mut l, from);
        let (wcp, wrp) = glove.power(1);
        println!("{:<18} WCP {wcp:>2} WRP {wrp:>3}  climbs off at {start:.1} m/s, boosts {up:.2} m", glove.name());
        // Two pairs share a grip on purpose. Every other tier climbs clearly higher.
        if matches!(glove, Glove::Custom | Glove::Gilded | Glove::Celestial) {
            assert!((up - last.0).abs() < 0.01 && (start - last.1).abs() < 0.01);
        } else {
            assert!(up > last.0 + 0.3 && start > last.1 + 0.15, "no real step up at {}", glove.name());
        }
        last = (up, start);
    }
    assert!((14.0..16.0).contains(&last.0), "the best grip is worth fifteen metres: {}", last.0);
}

#[test]
fn nothing_grabs_or_boosts_off_a_wall_while_falling() {
    let wall = [slab([-60.0, -60.0, -14.0], [60.0, 60.0, -10.0])];
    // Every way of asking, at every pace of falling.
    for vy in [-0.6f32, -1.5, -4.0, -12.0, -30.0] {
        for wish in [Vec2::ZERO, Vec2::Y] {
            for left in [LeftGear::None, LeftGear::MagRail, LeftGear::Grappler, LeftGear::Clamp] {
                let mut l = midair(&wall, Vec3::new(0.0, 0.0, -9.5), Vec3::Y * vy);
                (l.p.loadout.left, l.input.wish) = (left, wish);
                for k in 0..24 {
                    l.input.jump = k % 4 < 2;
                    // The second half of the presses with the view flicked away.
                    (l.input.yaw, l.input.pitch) = if k % 8 < 4 { (0.0, 0.0) } else { (PI, UP) };
                    l.tick();
                }
                let caught = l.did(Trick::WallClimb) || l.did(Trick::Wcb) || l.did(Trick::Failboost);
                assert_eq!(caught, left == LeftGear::Clamp, "falling at {vy} with {left:?}, keys {wish}: {:?}", l.tricks());
            }
        }
    }
}

#[test]
fn a_boost_pressed_after_the_climb_has_turned_into_a_fall_is_refused() {
    // Let go near the end of a climb, wait until it drops, then ask for the boost.
    let late = |left: LeftGear| {
        let mut l = at_wall(Glove::Runner);
        l.p.loadout.left = left;
        l.input.jump = true;
        l.until(0.3, |p| p.state == MoveState::WallClimb);
        l.run(0.6);
        l.input.jump = false;
        l.until(0.5, |p| p.vel.y < -1.0);
        (l.input.yaw, l.input.pitch) = (PI, UP);
        l.tap_jump();
        l.did(Trick::Wcb) || l.did(Trick::Failboost)
    };
    assert!(!late(LeftGear::None));
}

#[test]
fn climbing_needs_no_keys_either() {
    let climb = |wish: Vec2, vy: f32| {
        let mut l = at_wall(Glove::Runner);
        if vy != 0.0 {
            l.p = PlayerSim::new(l.p.pos + Vec3::Y * 12.0, 0.0);
            l.p.vel.y = vy;
        }
        l.input.wish = wish;
        l.input.jump = true;
        let y = l.p.pos.y;
        let mut top = y;
        for _ in 0..90 {
            l.tick();
            top = top.max(l.p.pos.y);
        }
        (l.did(Trick::WallClimb), top - y)
    };
    let (free, high) = climb(Vec2::ZERO, 0.0);
    let (held, same) = climb(Vec2::Y, 0.0);
    assert!(free && held && (high - same).abs() < 0.1 && high > 3.0, "{high} and {same}");
    assert!(climb(Vec2::ZERO, 4.0).0, "in midair on the way up");
    assert!(!climb(Vec2::ZERO, -6.0).0, "never while falling");
    // Holding another way means that way: no climb, just a jump.
    for away in [Vec2::NEG_Y, Vec2::X, Vec2::NEG_X] {
        assert!(!climb(away, 0.0).0, "{away} climbed");
    }
}

#[test]
fn a_ledge_is_in_reach_without_keys() {
    let mut l = Lab::new(&[runway(60.0), slab([-5.0, 0.0, -30.0], [5.0, 2.1, -10.0])], Vec3::new(0.0, 0.05, -9.4));
    l.tap_jump();
    l.until(1.5, |p| p.grounded && p.pos.y > 2.0);
    assert!(l.did(Trick::Ledge));
}
