//! What goes on the legs besides boots: the energy can, the cyber leg, the scope and
//! the radio.

mod common;
use common::*;
use shared::glam::{Vec2, Vec3};
use shared::loadout::*;
use shared::movement::*;

fn tap_hip(l: &mut Lab) {
    l.input.hip = true;
    l.tick();
    l.input.hip = false;
    l.tick();
}

// --- energy can ------------------------------------------------------------------

#[test]
fn a_tap_drinks_and_gets_back_on_both_feet() {
    let hurt = || {
        let floor = slab([-90.0, -2.0, -90.0], [90.0, 0.0, 90.0]);
        let mut l = midair(&[floor], Vec3::Y * 24.0, Vec3::new(0.0, 0.0, -9.0));
        l.p.loadout.hip = HipGear::Can;
        l.forward().until(4.0, |p| p.grounded);
        l.run(0.15);
        assert!(l.p.state == MoveState::Stagger && l.p.health < 60.0, "{:?} {}", l.p.state, l.p.health);
        l
    };
    let mut l = hurt();
    let before = l.p.health;
    tap_hip(&mut l);
    assert!(l.p.health - before > 50.0 && l.p.state == MoveState::Run && l.log.contains(&MoveEvent::Drink), "{before} -> {}", l.p.health);
    // Running again while anybody else would still be limping.
    let mut limp = hurt();
    l.run(0.4);
    limp.run(0.4);
    assert!(l.p.speed() > limp.p.speed() + 2.0, "{} against {}", l.p.speed(), limp.p.speed());
    // One can at a time.
    l.log.clear();
    tap_hip(&mut l);
    assert!(l.log.contains(&MoveEvent::GearDenied) && !l.log.contains(&MoveEvent::Drink));
}

#[test]
fn a_thrown_can_is_one_more_jump() {
    let hop = |throw: bool, wait: f32| {
        let mut l = midair(&[], Vec3::ZERO, Vec3::new(0.0, -6.0, -10.0));
        l.p.loadout.hip = HipGear::Can;
        l.input.pitch = -1.2;
        l.input.hip = throw;
        l.run(0.2);
        l.input.hip = false;
        assert_eq!(l.p.can.is_some(), throw);
        l.run(wait);
        l.tap_jump();
        l
    };
    let l = hop(true, 0.08);
    println!("can hop: {:.1} up at {:.1} m/s", l.p.vel.y, l.p.speed());
    assert!(l.did(Trick::CanHop) && l.p.vel.y > 10.0 && l.p.speed() > 11.0 && l.p.can.is_none());
    assert!(!hop(false, 0.08).did(Trick::CanHop));
    assert!(!hop(true, 1.2).did(Trick::CanHop), "long gone");
    // Drinking it is not throwing it.
    let mut l = midair(&[], Vec3::ZERO, Vec3::ZERO);
    l.p.loadout.hip = HipGear::Can;
    tap_hip(&mut l);
    assert!(l.p.can.is_none());
}

// --- cyber leg -------------------------------------------------------------------

#[test]
fn the_leg_kicks_fifteen_metres_up_once_in_midair() {
    let mut l = Lab::full_speed(&[runway(200.0)]);
    l.p.loadout.hip = HipGear::CyberLeg;
    let v = l.p.speed();
    // Turned right with the keys on the way.
    l.input.wish = Vec2::X;
    let y = l.p.pos.y;
    tap_hip(&mut l);
    assert!(l.p.vel.x > v * 0.9 && l.p.vel.z.abs() < 1.5, "{}", l.p.vel);
    let mut top = 0f32;
    while l.p.vel.y > 0.0 {
        l.tick();
        top = top.max(l.p.pos.y - y);
    }
    println!("upshift: {top:.1} m");
    assert!((14.0..15.6).contains(&top));
    // That one was free: there is one for midair, and then no more.
    assert!(l.p.upshift_ready);
    l.run(1.0);
    tap_hip(&mut l);
    assert!(l.p.vel.y > 20.0 && !l.p.upshift_ready);
    l.run(0.5);
    l.log.clear();
    tap_hip(&mut l);
    assert!(l.log.contains(&MoveEvent::Denied(Denied::Upshift)));
}

#[test]
fn the_leg_turns_long_jumps_and_downshifts() {
    let jump = |hip: HipGear, wish: Vec2| {
        let mut l = Lab::full_speed(&[runway(30.0)]);
        l.p.loadout.hip = hip;
        l.until(3.0, |p| p.pos.z < -28.5);
        l.input.wish = wish;
        l.input.charge = true;
        l.tap_jump();
        assert!(l.did(Trick::LongJump));
        l.p.vel
    };
    let (plain, right, up) = (jump(HipGear::None, Vec2::Y), jump(HipGear::CyberLeg, Vec2::X), jump(HipGear::CyberLeg, Vec2::ZERO));
    println!("long jump {plain:.1}, kinetic to the right {right:.1}, with no keys {up:.1}");
    let speed = |v: Vec3| v.with_y(0.0).length();
    assert!(right.x > speed(plain) * 1.1 && right.z.abs() < 1.0, "all of it, and more, where the keys point");
    assert!(up.y > plain.y + 4.0 && speed(up) < speed(plain) * 0.5, "speed becomes height");
    let shift = |hip: HipGear| {
        let mut l = midair(&[], Vec3::ZERO, Vec3::new(0.0, 0.0, -20.0));
        l.p.loadout.hip = hip;
        l.input.wish = Vec2::X;
        (l.input.charge, l.input.crouch) = (true, true);
        l.tick();
        assert_eq!(l.p.state, MoveState::Downshift);
        l.p.vel
    };
    let (plain, turned) = (shift(HipGear::None), shift(HipGear::CyberLeg));
    assert!(plain.z < -19.0 && turned.x > 19.0 && turned.z.abs() < 1.0, "{plain} {turned}");
}

#[test]
fn with_the_leg_a_wallrun_loses_nothing() {
    let run = |hip: HipGear| {
        let wall = slab([1.6, -90.0, -90.0], [6.0, 90.0, 90.0]);
        let mut l = midair(&[wall], Vec3::new(0.8, 0.0, 0.0), Vec3::new(0.0, 3.0, -16.0));
        l.p.loadout.hip = hip;
        assert!(reach_for(&mut l, 1.0, 0.0, 0.4));
        l.run(1.2);
        assert!(l.p.state.is_wallrun());
        l.p.speed()
    };
    let (plain, leg) = (run(HipGear::None), run(HipGear::CyberLeg));
    println!("after 1.2 s of wallrun from 16 m/s: {plain:.1}, with the leg {leg:.1}");
    assert!(plain < 13.8 && leg > 15.7);
}

// --- scope and radio ---------------------------------------------------------------

#[test]
fn looking_through_the_scope_means_walking() {
    let mut l = Lab::full_speed(&[runway(200.0)]);
    l.p.loadout.leg = LegGear::Scope;
    let tap = |l: &mut Lab| {
        l.input.leg = true;
        l.tick();
        l.input.leg = false;
        l.run(1.0);
    };
    tap(&mut l);
    assert!(l.p.scoped && l.p.speed() < 4.0, "{}", l.p.speed());
    tap(&mut l);
    assert!(!l.p.scoped);
    l.run(1.5);
    assert!(l.p.speed() > 10.0);
    // Taking it off puts it down.
    tap(&mut l);
    l.p.loadout.leg = LegGear::None;
    l.tick();
    assert!(!l.p.scoped);
}

#[test]
fn the_radio_goes_round_its_stations_and_off() {
    let mut l = Lab::new(&[runway(20.0)], Vec3::new(0.0, 0.05, 0.0));
    l.p.loadout.leg = LegGear::Radio;
    let mut heard = vec![];
    for _ in 0..=STATIONS {
        l.input.leg = true;
        l.tick();
        l.input.leg = false;
        l.tick();
        heard.push(l.p.radio);
    }
    assert_eq!(heard, (1..=STATIONS).chain([0]).collect::<Vec<_>>());
    assert!(l.log.contains(&MoveEvent::Radio(1)) && l.log.contains(&MoveEvent::Radio(0)));
}
