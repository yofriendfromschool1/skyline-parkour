//! What goes on the back: cables of one's own, the phase sword, the street deck, the
//! uncapper, and what the stim does to a long jump.

mod common;
use common::*;
use shared::glam::{Vec2, Vec3};
use shared::loadout::*;
use shared::movement::*;
use shared::protocol::MAX_LINES;
use std::f32::consts::{FRAC_PI_2, PI};

fn wearing(l: &mut Lab, back: BackGear) {
    l.p.loadout.back = back;
}
fn tap_back(l: &mut Lab) {
    l.input.back = true;
    l.tick();
    l.input.back = false;
    l.tick();
}
fn tap_arm(l: &mut Lab) {
    l.input.left = true;
    l.tick();
    l.input.left = false;
    l.tick();
}

// --- zipline pack ----------------------------------------------------------------

/// A roof, and a lower one across a gap.
fn two_roofs() -> Lab {
    let a = slab([-20.0, -30.0, -8.0], [20.0, 0.0, 12.0]);
    let b = slab([-20.0, -30.0, -60.0], [20.0, -4.0, -24.0]);
    let mut l = Lab::new(&[a, b], Vec3::new(0.0, 0.05, 4.0));
    wearing(&mut l, BackGear::ZipPack);
    l
}

/// Stand at `x`, plant a pole, go over to the far roof and plant the other end there.
fn string_up(l: &mut Lab, x: f32) {
    stand(l, Vec3::new(x, 0.05, 1.0));
    tap_back(l);
    stand(l, Vec3::new(x, -3.95, -28.0));
    tap_arm(l);
}

fn stand(l: &mut Lab, at: Vec3) {
    l.p.pos = at;
    l.p.vel = Vec3::ZERO;
    (l.input.yaw, l.input.pitch) = (0.0, 0.0);
    l.run(0.3);
}

#[test]
fn a_pole_is_planted_by_hand_and_never_thrown() {
    // Wherever the view goes, over the whole roof and the next: within an arm's length.
    let mut l = two_roofs();
    stand(&mut l, Vec3::new(0.0, 0.05, -4.0));
    let mut far = 0f32;
    for k in 0..90 {
        l.input.pitch = -1.5 + k as f32 / 60.0;
        l.run(0.03);
        let at = l.p.pole_spot(&l.world, &l.tune).expect("there is always room at one's feet");
        far = far.max(at.distance(l.p.pos));
    }
    println!("furthest pole {far:.2} m from the feet");
    assert!(far > 1.5 && far <= 3.0);
    // From here the far roof is out of reach, looked at or not.
    l.input.pitch = -0.5;
    l.run(0.05);
    tap_back(&mut l);
    let first = l.p.line_start.unwrap();
    assert!(first.distance(l.p.pos) <= 3.0);
    l.input.pitch = -0.14;
    l.run(0.05);
    tap_arm(&mut l);
    assert!(l.p.lines.is_empty() && l.log.contains(&MoveEvent::Denied(Denied::LineBlocked)), "{:?}", l.log);
    // Over there the pack's own key finishes it as well.
    stand(&mut l, Vec3::new(0.0, -3.95, -28.0));
    tap_back(&mut l);
    assert!(l.p.lines.len() == 1 && l.p.line_start.is_none(), "{:?}", l.log);
    // In midair there is nothing to stand it on.
    let mut l = two_roofs();
    l.p.pos.y = 9.0;
    l.tick();
    tap_back(&mut l);
    assert!(l.p.line_start.is_none() && l.log.contains(&MoveEvent::GearDenied));
}

#[test]
fn three_cables_of_ones_own_and_no_more() {
    let mut l = two_roofs();
    for (k, x) in [-9.0, 0.0, 9.0].into_iter().enumerate() {
        string_up(&mut l, x);
        assert_eq!((l.p.lines.len(), l.p.line_start), (k + 1, None), "{:?}", l.log);
    }
    let z = l.p.lines[1];
    println!("cable of {:.1} m, {:.1} down", z.length(), z.a.y - z.b.y);
    assert!(z.a.distance(Vec3::new(0.0, POLE, 1.0)) < 0.5 && (z.b.y - (POLE - 4.0)).abs() < 0.05 && z.b.z < -24.0);
    l.log.clear();
    stand(&mut l, Vec3::new(-15.0, 0.05, 8.0));
    l.input.pitch = 0.9;
    l.run(0.1);
    tap_back(&mut l);
    assert!(l.log.contains(&MoveEvent::Denied(Denied::Lines)) && l.p.lines.len() == MAX_LINES);
}

#[test]
fn a_cable_carries_both_ways() {
    let mut l = two_roofs();
    string_up(&mut l, 0.0);
    // Down it, from a jump.
    l.p.pos = Vec3::new(0.0, 0.05, 0.0);
    l.input = MoveInput { wish: Vec2::Y, ..Default::default() };
    l.tap_jump();
    l.until(1.5, |p| p.state == MoveState::Zipline);
    l.until(6.0, |p| p.state != MoveState::Zipline);
    assert!(l.p.pos.z < -20.0, "{}", l.p.pos);
    // And back up again with a run at it, looking the other way.
    l.input.wish = Vec2::ZERO;
    l.until(3.0, |p| p.grounded);
    l.run(1.2);
    let z = l.p.lines[0];
    l.p.pos = z.b - Vec3::new(0.0, POLE - 0.05, -2.0);
    l.p.vel = Vec3::Z * 12.0;
    l.input = MoveInput { wish: Vec2::Y, yaw: PI, ..Default::default() };
    l.tick();
    l.tap_jump();
    l.until(1.5, |p| p.state == MoveState::Zipline);
    l.until(9.0, |p| p.state != MoveState::Zipline);
    assert!(l.p.pos.z > -6.0 && l.p.pos.y > -1.0, "{}", l.p.pos);
}

#[test]
fn facing_a_cable_takes_it_back() {
    let mut l = two_roofs();
    string_up(&mut l, -9.0);
    string_up(&mut l, 9.0);
    let keep = l.p.lines[1];
    // At the first one's pole.
    stand(&mut l, Vec3::new(-9.0, 0.05, 6.0));
    tap_back(&mut l);
    assert!(l.p.lines == vec![keep] && l.log.iter().any(|e| matches!(e, MoveEvent::LineBack(_))), "{:?}", l.p.lines);
    // Taking the pack off takes them all down.
    wearing(&mut l, BackGear::None);
    l.tick();
    assert!(l.p.lines.is_empty());
}

#[test]
fn cables_need_room() {
    let mut l = two_roofs();
    l.world = shared::BoxWorld::new(&[slab([-20.0, -30.0, -8.0], [20.0, 0.0, 12.0]), slab([-20.0, -30.0, -60.0], [20.0, -4.0, -24.0]), slab([-20.0, -0.6, -16.0], [20.0, 1.2, -15.0])]);
    string_up(&mut l, 0.0);
    assert!(l.p.lines.is_empty() && l.log.contains(&MoveEvent::Denied(Denied::LineBlocked)), "{:?}", l.log);
    assert!(l.p.line_start.is_some(), "the first pole still stands");
    // It can be moved a few steps, and pressed on once more it is gone.
    let first = l.p.line_start;
    stand(&mut l, Vec3::new(4.0, 0.05, 3.0));
    tap_back(&mut l);
    assert!(l.p.line_start.is_some() && l.p.line_start != first);
    l.run(0.3);
    tap_back(&mut l);
    assert_eq!(l.p.line_start, None);
}

// --- phase sword -----------------------------------------------------------------

#[test]
fn a_parry_turns_the_fall_into_speed() {
    let drop = |height: f32, vx: f32, parry: Option<f32>| {
        let floor = slab([-300.0, -2.0, -300.0], [300.0, 0.0, 300.0]);
        let mut l = midair(&[floor], Vec3::new(0.0, height, 0.0), Vec3::new(0.0, 0.0, -vx));
        wearing(&mut l, BackGear::Sword);
        let fall = (2.0 * height / l.tune.gravity_down).sqrt();
        if let Some(early) = parry {
            l.run(fall - early);
            tap_back(&mut l);
        }
        l.until(9.0, |p| p.grounded || p.state == MoveState::Dead);
        l.run(0.02);
        l
    };
    let l = drop(12.0, 10.0, Some(0.12));
    println!("parry after 12 m at 10 m/s: {:.1} m/s", l.p.speed());
    let fall = (2.0f32 * 23.0 * 12.0).sqrt();
    assert!(l.did(Trick::Parry) && l.p.health == 100.0);
    assert!((l.p.speed() - fall.hypot(10.0)).abs() < 1.0, "{} from {fall:.1} down", l.p.speed());
    // Twice the height that kills, but not more, and not without it.
    let lethal = 29.0f32.powi(2) / 46.0;
    assert!(drop(lethal * 1.9, 5.0, Some(0.12)).did(Trick::Parry));
    assert!(!drop(lethal * 2.2, 5.0, Some(0.12)).did(Trick::Parry));
    assert!(!drop(12.0, 10.0, None).did(Trick::Parry));
    // Swung far too early it is no parry.
    assert!(!drop(12.0, 10.0, Some(0.8)).did(Trick::Parry));
}

#[test]
fn the_sword_goes_through_a_building_with_its_speed() {
    let house = slab([-30.0, 0.0, -60.0], [30.0, 40.0, -22.0]);
    let mut l = Lab::full_speed(&[runway(200.0), house]);
    wearing(&mut l, BackGear::Sword);
    l.until(5.0, |p| p.pos.z < -20.0);
    let v = l.p.speed();
    tap_back(&mut l);
    assert_eq!(l.p.state, MoveState::Phase, "{:?}", l.log);
    // Led a little to the right on the way out.
    l.input.yaw = -0.6;
    let t = l.until(4.0, |p| p.state != MoveState::Phase);
    println!("38 m of building in {t:.2} s, {v:.1} in, {:.1} out", l.p.speed());
    assert!(l.p.pos.z < -60.3 && (l.p.speed() - v).abs() < 0.5 && l.p.vel.x > 4.0, "{} {}", l.p.pos, l.p.vel);
    assert!(l.did(Trick::PhaseThrough));
    // Five seconds until the next one.
    assert!(l.p.back_charge(&l.tune) < 0.7);
    // Something without a far side is refused, and so is thin air.
    for solids in [vec![runway(200.0), slab([-30.0, 0.0, -190.0], [30.0, 40.0, -22.0])], vec![runway(200.0)]] {
        let mut l = Lab::full_speed(&solids);
        wearing(&mut l, BackGear::Sword);
        l.until(5.0, |p| p.pos.z < -20.0);
        tap_back(&mut l);
        assert!(l.p.state != MoveState::Phase && l.log.contains(&MoveEvent::Denied(Denied::Sword)));
    }
}

#[test]
fn held_it_slips_through_props_by_itself() {
    let run = |auto: bool, speed: f32| {
        let crate_ = slab([-3.0, 0.0, -32.0], [3.0, 3.0, -30.0]);
        let mut l = Lab::new(&[runway(200.0), crate_], Vec3::new(0.0, 0.05, -4.0));
        wearing(&mut l, BackGear::Sword);
        if auto {
            l.input.back = true;
            l.run(0.5);
            l.input.back = false;
            l.tick();
            assert!(l.p.auto_phase && l.log.contains(&MoveEvent::AutoPhase(true)));
        }
        l.forward();
        l.p.vel = Vec3::new(0.0, 0.0, -speed);
        // At more than running speed only a slide gets there.
        l.input.down = speed > 11.0;
        l.run(3.2);
        l
    };
    let l = run(true, 22.0);
    assert!(l.did(Trick::PropPhase) && l.p.pos.z < -34.0, "{:?} {}", l.tricks(), l.p.pos);
    assert!(l.p.back_charge(&l.tune) == 1.0, "props cost nothing");
    // Not at a stroll, and not unless it was switched on.
    assert!(!run(true, 9.0).did(Trick::PropPhase) && !run(false, 22.0).did(Trick::PropPhase));
    // Held again, it is off.
    let mut l = run(true, 0.0);
    l.input = MoveInput { back: true, yaw: FRAC_PI_2, ..Default::default() };
    l.p.pos = Vec3::new(10.0, 0.05, 5.0);
    l.run(0.5);
    assert!(!l.p.auto_phase);
}

// --- street deck -----------------------------------------------------------------

#[test]
fn the_deck_rides_faster_than_legs_and_ollies_by_itself() {
    let curb = slab([-20.0, 0.0, -80.0], [20.0, 0.9, -79.0]);
    let mut l = Lab::new(&[runway(400.0), curb], Vec3::new(0.0, 0.05, 5.0));
    wearing(&mut l, BackGear::Deck);
    tap_back(&mut l);
    assert_eq!((l.p.state, l.p.deck), (MoveState::Skate, Some(Deck::Ride)));
    l.forward().until(9.0, |p| p.pos.z < -70.0);
    let v = l.p.speed();
    println!("on the deck: {v:.1} m/s");
    assert!(v > 15.0);
    l.until(3.0, |p| p.pos.z < -84.0);
    l.until(2.0, |p| p.grounded);
    assert!(l.did(Trick::Ollie) && l.p.state == MoveState::Skate && l.p.speed() > v - 1.0, "{:?} {}", l.tricks(), l.p.speed());
    // A jump stays on it, Crouch gets off.
    l.tap_jump();
    l.until(3.0, |p| p.grounded);
    l.tick();
    assert_eq!(l.p.state, MoveState::Skate);
    l.input.crouch = true;
    l.run(0.05);
    assert!(l.p.deck.is_none() && l.p.state != MoveState::Skate);
}

#[test]
fn armed_in_midair_the_landing_rolls_on() {
    let land = |arm: bool| {
        let floor = slab([-300.0, -2.0, -300.0], [300.0, 0.0, 300.0]);
        let mut l = midair(&[floor], Vec3::new(0.0, 14.0, 0.0), Vec3::new(0.0, 0.0, -9.0));
        wearing(&mut l, BackGear::Deck);
        if arm {
            tap_back(&mut l);
            assert!(l.p.deck_armed);
        }
        l.forward().until(4.0, |p| p.grounded);
        l.run(0.05);
        l
    };
    let mut l = land(true);
    println!("deck landing from 14 m at 9 m/s: {:.1} m/s", l.p.speed());
    assert!(l.did(Trick::DeckLanding) && l.p.state == MoveState::Skate && l.p.health == 100.0 && l.p.speed() > 20.0);
    // Not stuck on it: the next jump is an ordinary one, board gone.
    l.tap_jump();
    l.run(0.03);
    assert!(l.p.deck.is_none() && l.p.vel.y > 5.0 && l.p.state == MoveState::Air);
    let l = land(false);
    assert!(!l.did(Trick::DeckLanding) && l.p.speed() < 9.5);
}

// --- uncapper --------------------------------------------------------------------

#[test]
fn the_uncapper_takes_the_limit_off() {
    let speed = |back: BackGear, off: bool| {
        let mut l = midair(&[], Vec3::ZERO, Vec3::new(0.0, 0.0, -90.0));
        wearing(&mut l, back);
        if off {
            tap_back(&mut l);
            l.p.vel = Vec3::new(0.0, 0.0, -90.0);
        }
        l.tick();
        l.p.vel.length()
    };
    assert!((speed(BackGear::None, false) - 75.0).abs() < 0.1, "250 studs a second for everyone");
    assert!((speed(BackGear::Uncapper, false) - 75.0).abs() < 0.1);
    assert!(speed(BackGear::Uncapper, true) > 89.9);
    // The suit has no limit of its own then either.
    let dive = |off: bool| {
        let mut l = midair(&[], Vec3::Y * 900.0, Vec3::new(0.0, -50.0, -10.0));
        wearing(&mut l, BackGear::Uncapper);
        if off {
            tap_back(&mut l);
        }
        l.input.pitch = -1.4;
        l.run(4.5);
        -l.p.vel.y
    };
    let (capped, free) = (dive(false), dive(true));
    println!("falling head first for four and a half seconds: {capped:.0} m/s capped, {free:.0} uncapped");
    assert!(capped < 75.1 && free > 120.0);
    // What a long jump adds no longer shrinks with speed.
    let jump = |off: bool| {
        let mut l = Lab::full_speed(&[runway(30.0)]);
        wearing(&mut l, BackGear::Uncapper);
        if off {
            tap_back(&mut l);
        }
        l.until(3.0, |p| p.pos.z < -27.0);
        l.p.vel = Vec3::new(0.0, 0.0, -40.0);
        l.input.charge = true;
        l.tap_jump();
        assert!(l.did(Trick::LongJump), "{:?}", l.tricks());
        l.p.speed()
    };
    let (capped, free) = (jump(false), jump(true));
    println!("long jump at 40 m/s: {capped:.1} capped, {free:.1} uncapped");
    assert!(free > capped + 2.0);
    // Switching it is the end of the combo.
    let mut l = midair(&[], Vec3::ZERO, Vec3::ZERO);
    wearing(&mut l, BackGear::Uncapper);
    for _ in 0..3 {
        l.p.flow.add(Trick::LongJump);
    }
    tap_back(&mut l);
    assert!(l.p.flow.chain == 0 && l.log.contains(&MoveEvent::Uncapped(true)));
}

// --- stim ------------------------------------------------------------------------

#[test]
fn crouch_and_the_stim_double_the_height_of_a_long_jump() {
    let rise = |stim: bool, crouch: bool| {
        let mut l = Lab::full_speed(&[runway(30.0)]);
        wearing(&mut l, BackGear::Overdrive);
        if stim {
            tap_back(&mut l);
        }
        l.until(3.0, |p| p.pos.z < -28.0);
        (l.input.charge, l.input.crouch) = (true, crouch);
        l.tap_jump();
        (l.input.charge, l.input.crouch) = (false, false);
        let leap = l.did(Trick::StimLeap);
        let mut top = 0f32;
        for _ in 0..200 {
            l.tick();
            top = top.max(l.p.pos.y);
        }
        (top, leap)
    };
    let (plain, high) = (rise(true, false), rise(true, true));
    println!("long jump with the stim in: {:.2} m, with Crouch held {:.2} m", plain.0, high.0);
    assert!(!plain.1 && high.1 && ((high.0 / plain.0) - 2.0).abs() < 0.12, "{}", high.0 / plain.0);
    assert!(!rise(false, true).1, "only with the stim in");
}
