//! Steering in the air: tight corners, real brakes, and no speed out of nothing.

mod common;
use common::*;
use shared::SIM_DT;
use shared::glam::{Vec2, Vec3};
use shared::loadout::BackGear;
use shared::movement::*;
use shared::rng::Rng;
use std::f32::consts::{FRAC_PI_2, PI};

const RUN: f32 = 10.7;

fn flying(speed: f32) -> Lab {
    let mut l = midair(&[slab([-300.0, -300.0, -300.0], [300.0, -290.0, 300.0])], Vec3::ZERO, Vec3::new(0.0, 5.0, -speed));
    l.input.wish = Vec2::Y;
    l
}

fn angle(l: &Lab, yaw: f32) -> f32 {
    flat(l.p.vel).angle_between(look_flat(yaw))
}

fn flat(v: Vec3) -> Vec3 {
    Vec3::new(v.x, 0.0, v.z)
}

/// Seconds until the flight points where the view was snapped to, how far it swung
/// out on the way, and the speed left.
fn corner(speed: f32, turn: f32) -> (f32, f32, f32) {
    let mut l = flying(speed);
    l.input.yaw = turn;
    let t = l.until(2.0, |p| flat(p.vel).angle_between(look_flat(turn)) < 0.12);
    (t, -l.p.pos.z, l.p.speed())
}

#[test]
fn ninety_degrees_round_a_corner_in_midair() {
    for (speed, within, out) in [(RUN, 0.35, 2.5), (15.0, 0.42, 4.0), (22.0, 0.60, 8.5), (32.0, 0.75, 16.0)] {
        for turn in [FRAC_PI_2, -FRAC_PI_2] {
            let (t, swing, left) = corner(speed, turn);
            println!("{speed:.1} m/s round 90 degrees: {t:.2} s, {swing:.1} m wide, {left:.1} m/s after it");
            assert!(t < within && swing < out);
            assert!(left > speed * 0.995 && left < speed + 0.05, "{speed} -> {left}");
        }
    }
    // All the way round with the keys forward: still without losing any.
    let (t, _, left) = corner(RUN, PI * 0.98);
    println!("180 degrees at a run: {t:.2} s, {left:.1} m/s");
    assert!(t < 0.6 && left > RUN * 0.99);
}

#[test]
fn a_smooth_turn_of_the_mouse_is_followed_closely() {
    // 180 degrees in 0.6 s, as round the corner of a tower, at dash speed.
    let mut l = flying(18.0);
    let mut worst = 0f32;
    for k in 0..72 {
        l.input.yaw = PI * k as f32 / 72.0;
        l.tick();
        worst = worst.max(angle(&l, l.input.yaw));
    }
    l.run(0.25);
    println!("mouse round in 0.6 s: at most {:.0} degrees behind, {:.0} a moment later, {:.1} m/s", worst.to_degrees(), angle(&l, PI).to_degrees(), l.p.speed());
    assert!(angle(&l, PI) < 0.15 && l.p.speed() > 17.3);
}

#[test]
fn counter_strafing_stops() {
    for (speed, within) in [(RUN, 0.27), (16.0, 0.40), (24.0, 0.58)] {
        for keys in [Vec2::NEG_Y, Vec2::new(0.0, -0.8)] {
            let mut l = flying(speed);
            l.run(0.05);
            l.input.wish = keys;
            let t = l.until(2.0, |p| p.vel.z > -0.6);
            println!("{speed:.1} m/s stopped in {t:.2} s, {:.1} m", -l.p.pos.z);
            assert!(t < within / keys.length().min(1.0), "{t}");
        }
        // Sideways against a sideways drift does the same.
        let mut l = flying(0.0);
        l.p.vel = Vec3::new(speed, 5.0, 0.0);
        l.input.wish = Vec2::NEG_X;
        assert!(l.until(2.0, |p| p.vel.x < 0.6) < within);
    }
    // On from there it builds up the other way, to a jog.
    let mut l = flying(RUN);
    l.input.wish = Vec2::NEG_Y;
    l.run(1.0);
    assert!((l.p.vel.z - l.tune.air_speed).abs() < 0.2, "{}", l.p.vel);
}

#[test]
fn strafing_makes_no_speed_out_of_nothing() {
    let cap = Tuning::default().air_speed;
    // Every pattern of keys and mouse there is, more or less.
    for seed in 0..200u64 {
        let mut r = Rng::new(seed);
        for start in [0.0, 6.0, RUN, 20.0] {
            let mut l = flying(start);
            let (spin, hold) = (r.range(-9.0, 9.0), r.range(0.05, 0.5));
            let mut until = 0.0;
            for _ in 0..360 {
                if l.t > until {
                    until = l.t + hold;
                    l.input.wish = Vec2::new(r.range(-1.0, 1.0).round(), r.range(-1.0, 1.0).round());
                }
                l.input.yaw += spin * SIM_DT;
                l.p.vel.y = l.p.vel.y.max(-10.0);
                l.tick();
                assert!(l.p.speed() <= start.max(cap) + 0.05, "seed {seed}: {start} -> {}", l.p.speed());
            }
        }
    }
    // Without keys nothing changes at all.
    let mut l = flying(RUN);
    l.input = MoveInput { yaw: 2.0, ..Default::default() };
    l.run(0.5);
    assert!((l.p.vel.z + RUN).abs() < 0.01 && l.p.vel.x == 0.0);
}

#[test]
fn a_jump_lands_on_whatever_was_picked() {
    // Off a roof at a run, down onto one metre of vent anywhere between two and eight
    // metres out, with nothing but the forward and back keys.
    for target in [2.0f32, 3.5, 5.0, 6.5, 8.0] {
        let vent = slab([-0.5, -3.0, -target - 0.5], [0.5, -1.5, -target + 0.5]);
        let mut l = midair(&[vent, slab([-60.0, -60.0, -60.0], [60.0, -50.0, 60.0])], Vec3::ZERO, Vec3::new(0.0, 7.7, -RUN));
        let floor = l.p.pos.y - 1.5;
        while !l.p.grounded && l.t < 3.0 {
            let (up, high) = (l.p.vel.y.max(0.0), l.p.pos.y);
            let down = (-l.p.vel.y).max(0.0);
            let left = up / 20.0 + ((down * down + 46.0 * (high + up * up / 40.0 - floor).max(0.0)).sqrt() - down) / 23.0;
            let need = (target + l.p.pos.z) / left.max(0.1);
            let speed = -l.p.vel.z;
            // Back only for what would really miss: it turns round at once.
            l.input.wish = if (speed - need) * left > 0.25 { Vec2::NEG_Y } else if speed < need - 0.4 { Vec2::Y } else { Vec2::ZERO };
            l.tick();
        }
        println!("aimed {target} m out: came down at {:.2}", -l.p.pos.z);
        assert!((-l.p.pos.z - target).abs() < 0.6 && l.p.pos.y > floor - 0.1, "missed: {}", l.p.pos);
    }
}

#[test]
fn both_numbers_in_the_tools_do_what_they_say() {
    let turn = |rate: f32| {
        let mut l = flying(20.0);
        l.tune.air_strafe_turn = rate;
        l.input.yaw = FRAC_PI_2;
        l.until(3.0, |p| flat(p.vel).angle_between(look_flat(FRAC_PI_2)) < 0.12)
    };
    let stop = |push: f32| {
        let mut l = flying(20.0);
        l.tune.air_control = push;
        l.input.wish = Vec2::NEG_Y;
        l.until(3.0, |p| p.vel.z > -0.5)
    };
    assert!(turn(8.0) < turn(5.5) && turn(5.5) < turn(2.5) * 0.7);
    assert!(stop(70.0) < stop(36.0) * 0.6 && stop(36.0) < stop(15.0) * 0.6);
}

fn off_a_wall() -> Lab {
    let wall = slab([1.6, -60.0, -190.0], [6.0, 60.0, 90.0]);
    let mut l = midair(&[wall], Vec3::new(0.8, 0.0, 0.0), Vec3::new(0.0, 3.0, -12.0));
    assert!(reach_for(&mut l, 1.0, 0.0, 0.4));
    l.run(0.5);
    l.tap_jump();
    assert!(l.did(Trick::WallKick));
    l
}

#[test]
fn a_kick_carries_away_from_the_wall_until_the_keys_say_otherwise() {
    // Looking along the wall: on along it, a step away and no further.
    let mut l = off_a_wall();
    let x = l.p.pos.x;
    l.run(0.7);
    println!("kick with W held: {:.1} m off the wall in 0.7 s", x - l.p.pos.x);
    assert!((0.7..2.2).contains(&(x - l.p.pos.x)));
    // Looking right round: back to the same wall, on the other arm.
    let mut l = off_a_wall();
    l.input.yaw = PI;
    l.input.jump = true;
    let t = l.until(0.6, |p| p.state == MoveState::WallrunL);
    println!("turned round after a kick: back on the wall in {t:.2} s at {:.1} m/s", l.p.speed());
    assert!(l.did(Trick::DoubleWallrun) && l.p.vel.z > 9.0);
}

#[test]
fn a_wallrun_does_not_start_before_there_is_wall_beside_it() {
    // The wall begins a few metres on; Up is held all the way there.
    for from in 0..20 {
        let wall = slab([1.6, -60.0, -90.0], [6.0, 60.0, -8.0]);
        let mut l = midair(&[wall], Vec3::new(0.9, 0.0, -2.0 - from as f32 * 0.2), Vec3::new(0.0, 4.0, -11.0));
        l.input = MoveInput { wish: Vec2::Y, yaw: -0.1, jump: true, ..Default::default() };
        l.until(1.5, |p| p.state.is_wallrun());
        l.input.yaw = 0.0;
        l.run(0.6);
        assert!(l.p.state.is_wallrun(), "let go again, starting {from}: {:?}", l.tricks());
        assert_eq!(l.tricks(), [Trick::Wallrun]);
    }
}

#[test]
fn a_hard_landing_is_not_escaped_into_a_wall() {
    let course = [runway(60.0), slab([-9.0, 0.0, -20.0], [9.0, 30.0, -4.0])];
    let mut l = Lab::new(&course, Vec3::new(0.0, 0.05, 0.0));
    l.p.loadout.back = BackGear::Sword;
    l.p.teleport(Vec3::new(0.0, 18.0, -1.0), 0.0);
    l.p.vel = Vec3::new(0.0, -28.0, -6.0);
    l.forward().until(2.0, |p| p.grounded);
    l.input.back = true;
    l.run(0.4);
    assert!(l.p.state == MoveState::Dead && !l.did(Trick::PhaseThrough), "{:?} {:?}", l.p.state, l.tricks());
}
