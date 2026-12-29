//! The classic rules, held to the letter: what each airtime allows, what timing
//! is worth, and how the big combos fit together. All of it bare-handed unless
//! a test says otherwise.

mod common;
use common::*;
use shared::SIM_DT;
use shared::glam::{Vec2, Vec3};
use shared::loadout::*;
use shared::movement::*;
use shared::world::*;
use std::f32::consts::{FRAC_PI_2, PI};

fn count(l: &Lab, t: Trick) -> usize {
    l.tricks().iter().filter(|x| **x == t).count()
}

fn runs(l: &Lab) -> usize {
    count(l, Trick::Wallrun) + count(l, Trick::DoubleWallrun)
}

fn denied(l: &Lab, d: Denied) -> bool {
    l.log.contains(&MoveEvent::Denied(d))
}

// --- wallrun arms ------------------------------------------------------------

/// Two walls 5 m apart and one more on each side further on, over nothing.
fn canyon() -> [Solid; 4] {
    [
        slab([2.5, -80.0, -60.0], [8.0, 60.0, 20.0]),
        slab([-8.0, -80.0, -60.0], [-2.5, 60.0, 20.0]),
        slab([4.0, -200.0, -180.0], [9.0, 20.0, -60.0]),
        slab([-9.0, -200.0, -180.0], [-4.0, 20.0, -60.0]),
    ]
}

#[test]
fn a_third_wallrun_is_refused_on_any_wall_until_grounded() {
    let mut l = midair(&canyon(), Vec3::new(1.8, 0.0, 10.0), Vec3::new(0.0, 3.0, -11.0));
    assert!(reach_for(&mut l, 1.0, 0.0, 0.4) && l.p.right_wallrun_used && !l.p.left_wallrun_used);
    l.run(0.5);
    l.kick(0.6); // a late kick, across
    assert!(reach_for(&mut l, -1.0, 0.0, 1.0), "the other arm has its own run: {:?}", l.tricks());
    assert!(l.p.left_wallrun_used);
    l.run(0.5);
    l.tap_jump();
    // Both arms are spent. Neither these walls nor the ones after them count.
    for k in 0..9 {
        let side = if k % 2 == 0 { 1.0 } else { -1.0 };
        assert!(!reach_for(&mut l, side, 0.0, 0.5), "run {} on {:?}", runs(&l), l.p.pos);
        // Put the body right against each wall in turn, moving along it.
        if (-63.0..-57.0).contains(&l.p.pos.z) {
            l.p.pos.z = -64.0; // past the gap between the two pairs
        }
        l.p.pos.x = side * if l.p.pos.z > -58.0 { 2.0 } else { 3.5 };
        l.p.vel = Vec3::new(0.0, 2.0, -11.0);
        assert!(!reach_for(&mut l, side, 0.0, 0.3), "{:?} at {}", l.tricks(), l.p.pos);
    }
    assert!(l.p.pos.z < -62.0, "never got to the further walls: {}", l.p.pos);
    assert_eq!(runs(&l), 2);
    assert!(denied(&l, Denied::Arm(0)) && denied(&l, Denied::Arm(1)));
}

#[test]
fn touching_ground_or_a_springboard_gives_both_arms_back() {
    let wall = slab([1.6, 0.0, -300.0], [5.0, 30.0, 40.0]);
    let pad = Pad { pos: Vec3::new(0.0, 0.0, -40.0), radius: 4.0, launch: Vec3::new(0.0, 16.0, -11.0) };
    let mut l = Lab::with(&[runway(300.0), wall], Features::new(vec![pad], vec![], vec![]), Vec3::new(0.6, 0.05, 6.0));
    let spend = |l: &mut Lab| {
        l.p.left_wallrun_used = true;
        l.p.right_wallrun_used = true;
        l.p.wcb_charges = 0;
    };
    let fresh = |l: &Lab| !l.p.left_wallrun_used && !l.p.right_wallrun_used && l.p.wcb_charges == MAX_WCB;
    l.forward().run(0.5);
    l.tap_jump();
    spend(&mut l);
    l.run(0.2);
    assert!(!fresh(&l), "nothing comes back in the air");
    l.until(2.0, |p| p.grounded);
    l.tick();
    assert!(fresh(&l));
    // Straight off a springboard, without ever counting as grounded.
    l.p.pos = Vec3::new(0.6, 1.0, -36.5);
    l.p.vel = Vec3::new(0.0, -6.0, -9.0);
    l.p.grounded = false;
    l.p.state = MoveState::Air;
    spend(&mut l);
    l.until(1.0, |p| p.vel.y > 8.0);
    assert!(l.did(Trick::Springboard) && fresh(&l));
}

#[test]
fn the_same_arm_cannot_run_a_second_wall() {
    // Two separate walls, both on the right, the second one set back a little.
    let walls = [slab([1.6, -60.0, -12.0], [6.0, 60.0, 20.0]), slab([2.4, -90.0, -150.0], [6.0, 60.0, -16.0])];
    let mut l = midair(&walls, Vec3::new(0.8, 0.0, 4.0), Vec3::new(0.0, 3.0, -11.0));
    assert!(reach_for(&mut l, 1.0, 0.0, 0.4));
    l.until(2.0, |p| !p.state.is_wallrun());
    l.p.pos = Vec3::new(1.7, l.p.pos.y, -20.0);
    l.p.vel = Vec3::new(0.0, 2.0, -11.0);
    assert!(!reach_for(&mut l, 1.0, 0.0, 0.6), "a new wall is not a new arm");
    assert!(denied(&l, Denied::Arm(1)));
    // Seen the other way round, the same wall is on the left arm, which is free.
    l.p.pos.x = 1.7;
    l.p.vel = Vec3::new(0.0, 2.0, 11.0);
    assert!(reach_for(&mut l, -1.0, PI, 0.4), "{:?}", l.tricks());
}

/// On the right-hand wall, moments into a run.
fn right_run() -> Lab {
    let wall = slab([1.6, -60.0, -90.0], [6.0, 60.0, 90.0]);
    let mut l = midair(&[wall], Vec3::new(0.8, 0.0, 0.0), Vec3::new(0.0, 3.0, -12.0));
    assert!(reach_for(&mut l, 1.0, 0.0, 0.4));
    l.run(0.3);
    l
}

#[test]
fn double_wallrun_by_quickturn() {
    let mut l = right_run();
    let speed = l.p.speed();
    l.input.yaw = PI;
    l.input.quickturn = true;
    l.tick();
    l.input.quickturn = false;
    assert_eq!(l.p.state, MoveState::WallrunL);
    assert!(l.did(Trick::DoubleWallrun) && l.p.vel.z > speed * 0.9, "{}", l.p.vel);
    // And that was the last one: turning again does nothing more.
    l.run(0.3);
    l.input.yaw = 0.0;
    l.input.quickturn = true;
    l.tick();
    l.input.quickturn = false;
    assert!(!reach_for(&mut l, 1.0, 0.0, 0.4) && runs(&l) == 2);
}

#[test]
fn double_wallrun_by_kicking_off_and_turning_round() {
    for (turn, how) in [(0.0, "instantly"), (0.16, "with a fast flick"), (0.30, "with a slower one")] {
        let mut l = right_run();
        l.run(0.2);
        l.tap_jump();
        assert!(l.did(Trick::WallKick));
        let speed = l.p.speed();
        // The mouse goes round, then Up again.
        let ticks = (turn / SIM_DT) as usize;
        for k in 1..=ticks {
            l.input.yaw = PI * k as f32 / ticks as f32;
            l.tick();
        }
        l.input.yaw = PI;
        l.input.jump = true;
        l.until(0.3, |p| p.state == MoveState::WallrunL);
        l.input.jump = false;
        assert!(l.did(Trick::DoubleWallrun), "turned {how}: {:?}", l.tricks());
        assert!(l.p.vel.z > speed * 0.8, "speed lost turning {how}: {}", l.p.vel);
        l.run(0.45);
        assert_eq!(l.p.state, MoveState::WallrunL, "did not hold, turned {how}: {}", l.p.pos);
        let gap = 1.6 - l.p.pos.x;
        assert!(gap < 0.5, "still {gap} m off the wall");
    }
}

#[test]
fn double_wallrun_by_turning_on_the_wall() {
    // No kick at all: turn round with the mouse while Up is held.
    let mut l = right_run();
    l.input.jump = true;
    for k in 1..=18 {
        l.input.yaw = PI * k as f32 / 18.0;
        l.tick();
    }
    l.run(0.1);
    assert_eq!(l.p.state, MoveState::WallrunL, "{:?}", l.tricks());
    assert_eq!(runs(&l), 2);
}

#[test]
fn wallruns_last_1_35_seconds_scaled_by_gloves_and_gear() {
    let time = |glove: Glove, left: LeftGear| {
        let wall = slab([1.6, -60.0, -90.0], [6.0, 60.0, 90.0]);
        let mut l = midair(&[wall], Vec3::new(0.8, 0.0, 0.0), Vec3::new(0.0, 3.0, -12.0));
        l.p.loadout = Loadout { glove, left, ..Default::default() };
        assert!(reach_for(&mut l, 1.0, 0.0, 0.4));
        l.until(6.0, |p| !p.state.is_wallrun())
    };
    let base = time(Glove::Runner, LeftGear::None);
    let glove = time(Glove::Radiant, LeftGear::None);
    let rail = time(Glove::Runner, LeftGear::MagRail);
    let clamp = time(Glove::Runner, LeftGear::Clamp);
    println!("wallrun {base:.2} s, Radiant {glove:.2}, rail {rail:.2}, clamp {clamp:.2}");
    assert!((base - 1.35).abs() < 0.03);
    assert!((glove / base - 1.78).abs() < 0.03);
    assert!((rail / base - 1.5).abs() < 0.03 && (clamp / base - 1.5).abs() < 0.03);
}

#[test]
fn speed_carries_into_a_wallrun_and_bleeds_if_held() {
    let wall = slab([1.6, -60.0, -90.0], [6.0, 60.0, 90.0]);
    let mut l = midair(&[wall], Vec3::new(0.8, 0.0, 0.0), Vec3::new(0.0, 3.0, -15.0));
    assert!(reach_for(&mut l, 1.0, 0.0, 0.4));
    let mut at = vec![];
    let along = |l: &Lab| -l.p.vel.z;
    let entry = along(&l);
    while l.p.state.is_wallrun() {
        at.push(along(&l));
        l.tick();
    }
    let k = |s: f32| at[(s / SIM_DT) as usize];
    println!("entry {entry:.1}, 0.2 s {:.1}, 0.7 s {:.1}, 1.3 s {:.1} m/s", k(0.2), k(0.7), k(1.3));
    assert!(entry > 14.5, "speed was lost going in: {entry}");
    assert!(k(0.2) > entry * 0.98, "a short run keeps it all");
    assert!(k(1.3) < entry * 0.80 && k(1.3) > entry * 0.70, "a long one does not");
    assert!(at.windows(2).skip(3).all(|w| w[1] <= w[0] + 0.05), "never speeds up by itself");
}

#[test]
fn a_dash_registers_after_fifteen_milliseconds() {
    // Up tapped again as fast as a key can go: let go for one tick, then down.
    let wall = slab([1.6, -60.0, -90.0], [6.0, 60.0, 90.0]);
    let mut l = midair(&[wall], Vec3::new(0.8, 0.0, 0.0), Vec3::new(0.0, 3.0, -14.5));
    assert!(reach_for(&mut l, 1.0, 0.0, 0.4));
    let before = l.p.speed();
    let start = l.t;
    l.input.yaw = 0.45;
    l.tick();
    assert!(!l.did(Trick::WallrunDash));
    l.input.jump = true;
    while !l.did(Trick::WallrunDash) {
        assert!(l.t - start < 0.05, "dash never came: {:?}", l.tricks());
        l.tick();
    }
    let held = l.t - start;
    println!("dash after {:.1} ms, {before:.1} -> {:.1} m/s", held * 1000.0, l.p.speed());
    assert!((0.015..0.026).contains(&held), "{held}");
    assert!(l.p.speed() > before + 2.5);
}

#[test]
fn a_mag_dash_takes_the_arm_on_the_wall() {
    let wall = slab([1.6, -60.0, -90.0], [5.0, 60.0, 90.0]);
    let dash = |spent: bool| {
        let mut l = midair(&[wall], Vec3::new(0.7, 0.0, 0.0), Vec3::new(0.0, 1.0, -11.0));
        l.p.loadout.left = LeftGear::MagRail;
        l.p.right_wallrun_used = spent;
        l.input.wish = Vec2::Y;
        l.input.yaw = 0.25;
        l.input.left = true;
        l.tick();
        l.input.left = false;
        l.run(0.05);
        l.input.jump = true;
        l.tick();
        l
    };
    let l = dash(false);
    assert!(l.did(Trick::MagDash) && l.p.right_wallrun_used && !l.p.left_wallrun_used);
    // With that arm already used there is nothing left to burn. The bounce stays.
    let l = dash(true);
    assert!(l.did(Trick::MagBounce) && !l.did(Trick::MagDash) && denied(&l, Denied::Arm(1)));
}

// --- wall climbs and boosts ------------------------------------------------------

#[test]
fn climbs_start_from_the_ground_or_rising_never_falling() {
    let wall = slab([-20.0, -60.0, -14.0], [20.0, 60.0, -10.0]);
    let attempt = |vy: f32, left: LeftGear| {
        let mut l = midair(&[wall], Vec3::new(0.0, 0.0, -9.4), Vec3::new(0.0, vy, 0.0));
        l.p.loadout.left = left;
        l.input.wish = Vec2::Y;
        l.input.jump = true;
        l.run(0.05);
        l.did(Trick::WallClimb)
    };
    assert!(attempt(5.0, LeftGear::None), "rising");
    assert!(attempt(0.0, LeftGear::None), "at the top");
    for vy in [-1.0, -3.0, -12.0] {
        assert!(!attempt(vy, LeftGear::None), "caught a wall while falling at {vy}");
        assert!(attempt(vy, LeftGear::Clamp), "a clamp always holds");
    }
    // From the ground, standing still.
    let mut l = Lab::new(&[runway(60.0), slab([-20.0, 0.0, -14.0], [20.0, 40.0, -10.0])], Vec3::new(0.0, 0.05, -9.5));
    l.input.wish = Vec2::Y;
    l.input.jump = true;
    l.tick();
    assert_eq!(l.p.state, MoveState::WallClimb);
}

/// Grab a tall wall from the ground, then flick round and up and press again
/// `held` seconds later. Returns the lab and the height gained from the grab.
fn wcb(held: f32, pitch: f32, glove: Glove) -> (Lab, f32) {
    let mut l = Lab::new(&[runway(200.0), slab([-20.0, 0.0, -14.0], [20.0, 90.0, -10.0])], Vec3::new(0.0, 0.05, -9.5));
    l.p.loadout.glove = glove;
    l.input.wish = Vec2::Y;
    l.input.jump = true;
    l.tick();
    assert_eq!(l.p.state, MoveState::WallClimb);
    let y = l.p.pos.y;
    l.input.jump = false;
    let ticks = (held / SIM_DT).round() as usize;
    for k in 1..ticks {
        if k + 3 >= ticks {
            (l.input.yaw, l.input.pitch) = (PI, pitch);
        }
        l.tick();
    }
    (l.input.yaw, l.input.pitch) = (PI, pitch);
    l.input.jump = true;
    l.tick();
    l.input.jump = false;
    let mut peak = 0f32;
    for _ in 0..200 {
        l.tick();
        peak = peak.max(l.p.pos.y - y);
    }
    (l, peak)
}

fn boost_of(l: &Lab) -> Boost {
    l.p.last_boost.expect("no boost happened")
}

const LOOK_UP: f32 = 1.0;

#[test]
fn boost_height_depends_on_timing() {
    println!("held   grade       gain, bare hands");
    let mut gains = vec![];
    for ms in [33.0, 66.0, 100.0, 133.0, 166.0, 200.0, 250.0, 400.0] {
        let (l, gain) = wcb(ms / 1000.0, LOOK_UP, Glove::Runner);
        let b = boost_of(&l);
        println!("{ms:3.0} ms  {:<10} {gain:.2} m", b.grade.label());
        assert!((b.ms - ms).abs() < 9.0, "HUD would say {:.0} ms for {ms:.0}", b.ms);
        let want = if ms <= 140.0 { BoostGrade::Crisp } else if ms <= 220.0 { BoostGrade::Good } else { BoostGrade::Fail };
        assert_eq!(b.grade, want, "at {ms} ms");
        gains.push((ms, gain));
    }
    for (ms, g) in &gains {
        if *ms <= 140.0 {
            assert!((4.9..=5.5).contains(g), "crisp boost at {ms} ms gave {g:.2} m");
        }
    }
    assert!(gains[..6].windows(2).all(|w| w[1].1 < w[0].1), "faster has to be higher: {gains:.2?}");
    let at = |ms: f32| gains.iter().find(|g| g.0 == ms).unwrap().1;
    assert!(at(200.0) < at(66.0) - 0.3, "hesitating has to cost something");
    assert!(at(250.0) < at(66.0) * 0.65, "a failboost is a small kick: {:.2}", at(250.0));
}

#[test]
fn boost_height_depends_on_looking_up() {
    let gains: Vec<f32> = [-0.4, 0.0, 0.35, 0.6, 0.9, 1.3].iter().map(|p| wcb(0.066, *p, Glove::Runner).1).collect();
    println!("pitch -23, 0, 20, 34, 52, 74 degrees: {gains:.2?} m");
    assert!(gains.windows(2).all(|w| w[1] >= w[0] - 0.02), "{gains:.2?}");
    assert!(gains[4] > gains[1] * 1.7, "looking up is what makes it high: {gains:.2?}");
}

#[test]
fn a_crisp_boost_beats_climbing_first() {
    let (_, crisp) = wcb(0.066, LOOK_UP, Glove::Runner);
    let (l, late) = wcb(0.66, LOOK_UP, Glove::Runner);
    assert_eq!(boost_of(&l).grade, BoostGrade::Fail);
    println!("crisp {crisp:.2} m, climb to the top then kick {late:.2} m");
    assert!(crisp > late);
}

#[test]
fn a_press_before_the_flick_finishes_still_boosts() {
    // Up is tapped 40 ms before the view has come round.
    let mut l = Lab::new(&[runway(200.0), slab([-20.0, 0.0, -14.0], [20.0, 90.0, -10.0])], Vec3::new(0.0, 0.05, -9.5));
    l.input.wish = Vec2::Y;
    l.input.jump = true;
    l.tick();
    l.input.jump = false;
    l.run(0.04);
    l.input.jump = true;
    l.input.pitch = LOOK_UP;
    for k in 0..6 {
        l.input.yaw = PI * k as f32 / 6.0;
        l.tick();
    }
    l.input.yaw = PI;
    l.run(0.02);
    assert!(l.did(Trick::Wcb), "{:?}", l.log);
}

/// Shaft of two tall walls with a floor at the bottom.
fn shaft() -> Lab {
    let walls = [runway(60.0), slab([-10.0, 0.0, -14.0], [10.0, 90.0, -10.0]), slab([-10.0, 0.0, -6.6], [10.0, 90.0, -1.6])];
    let mut l = Lab::new(&walls, Vec3::new(0.0, 0.05, -9.5));
    l.input.wish = Vec2::Y;
    l
}

/// Climb the wall ahead and boost off it after `held` seconds.
fn climb_and_boost(l: &mut Lab, toward: f32, held: f32) -> bool {
    (l.input.yaw, l.input.pitch, l.input.jump) = (toward, 0.3, false);
    l.tick();
    l.input.jump = true;
    for _ in 0..140 {
        l.tick();
        if l.p.state == MoveState::WallClimb {
            break;
        }
    }
    if l.p.state != MoveState::WallClimb {
        return false;
    }
    l.input.jump = false;
    l.run(held - SIM_DT * 2.0);
    (l.input.yaw, l.input.pitch) = (toward + PI, LOOK_UP);
    l.tick();
    l.input.jump = true;
    l.tick();
    true
}

#[test]
fn a_third_boost_is_refused_until_grounded() {
    let mut l = shaft();
    assert_eq!(l.p.wcb_charges, 2);
    assert!(climb_and_boost(&mut l, 0.0, 0.06) && l.p.wcb_charges == 1);
    assert!(climb_and_boost(&mut l, PI, 0.06) && l.p.wcb_charges == 0);
    assert!(l.did(Trick::Wcb) && l.did(Trick::DoubleWcb));
    let y = l.p.pos.y;
    println!("two boosts reach {y:.1} m and rising");
    assert!(climb_and_boost(&mut l, 0.0, 0.06), "a plain climb is still allowed");
    assert!(denied(&l, Denied::Boost), "{:?}", l.log);
    assert!(l.p.vel.y < 5.0, "a third boost went off: {}", l.p.vel);
    assert_eq!(l.log.iter().filter(|e| matches!(e, MoveEvent::Boost(_))).count(), 2);
    // No way to keep going up from here by climbing.
    let top = l.p.pos.y;
    for k in 0..6 {
        climb_and_boost(&mut l, if k % 2 == 0 { PI } else { 0.0 }, 0.06);
    }
    assert!(l.p.pos.y < top + 1.5, "climbed on without charges: {} -> {}", top, l.p.pos.y);
    // Down again, and both are back.
    l.input = MoveInput::default();
    l.until(8.0, |p| p.grounded || p.state == MoveState::Dead);
    l.p.health = 100.0;
    l.p.state = MoveState::Run;
    l.run(0.2);
    assert_eq!(l.p.wcb_charges, 2);
}

#[test]
fn a_failboost_does_not_lock_out_the_next_climb() {
    let mut l = shaft();
    assert!(climb_and_boost(&mut l, 0.0, 0.30));
    assert_eq!(boost_of(&l).grade, BoostGrade::Fail);
    assert!(l.did(Trick::Failboost) && !l.did(Trick::Wcb));
    // Straight back onto the wall it came off, or the one opposite.
    assert!(climb_and_boost(&mut l, 0.0, 0.06), "locked out after a failboost: {:?} {}", l.p.state, l.p.vel);
    assert_eq!(boost_of(&l).grade, BoostGrade::Crisp);
    assert!(l.p.vel.y > 12.0);
}

#[test]
fn a_climb_cannot_be_repeated_by_itself() {
    // Hold on, let go, hold on: one climb is all there is without a boost.
    let mut l = Lab::new(&[runway(60.0), slab([-20.0, 0.0, -14.0], [20.0, 90.0, -10.0])], Vec3::new(0.0, 0.05, -9.5));
    l.input.wish = Vec2::Y;
    let mut peak = 0f32;
    for k in 0..240 {
        // Held to the end of the climb, then hammered.
        l.input.jump = k < 92 || k % 8 < 5;
        l.tick();
        peak = peak.max(l.p.pos.y);
        if l.p.grounded && k > 60 {
            break;
        }
    }
    println!("one bare climb {peak:.2} m");
    assert!((3.0..4.2).contains(&peak), "{peak}");
}

// --- jumps -----------------------------------------------------------------------

#[test]
fn charge_jump_is_high_on_the_flat_and_long_at_an_edge() {
    let floor = [slab([-5.0, -2.0, -14.0], [5.0, 0.0, 10.0]), slab([-20.0, -2.0, -300.0], [20.0, 0.0, -19.0])];
    let jump = |z: f32, charge: bool| {
        let mut l = Lab::new(&floor, Vec3::new(0.0, 0.05, 9.0));
        l.forward().until(4.0, |p| p.pos.z < z);
        l.input.charge = charge;
        l.input.jump = true;
        l.tick();
        l.input = MoveInput { wish: Vec2::Y, ..Default::default() };
        let v = l.p.vel;
        let (z0, mut peak) = (l.p.pos.z, 0f32);
        l.until(3.0, |p| {
            peak = peak.max(p.pos.y);
            p.grounded
        });
        (l, v, z0, peak)
    };
    let (_, v, _, plain) = jump(-3.0, false);
    let (l, hv, _, high) = jump(-3.0, true);
    println!("jump {plain:.2} m, high jump {high:.2} m");
    assert!(l.did(Trick::HighJump) && !l.did(Trick::LongJump));
    assert!(high > plain * 1.5 && (hv.z - v.z).abs() < 0.3, "higher, not faster");
    let (l, v, z0, _) = jump(-13.0, true);
    println!("long jump {:.1} up, {:.1} forward, {:.1} m", v.y, -v.z, z0 - l.p.pos.z);
    assert!(l.did(Trick::LongJump) && !l.did(Trick::HighJump));
    // The classic arc: 38 up for every 85 forward, until legs cannot lift more.
    assert!((v.y - (-v.z * 38.0 / 85.0).min(l.tune.long_vy_max)).abs() < 0.1, "{v}");
    let long = z0 - l.p.pos.z;
    // Without the charge the edge gives a good jump too, lower and shorter.
    let (l, plain, z0, _) = jump(-13.0, false);
    assert!(l.did(Trick::EdgeJump) && plain.y < v.y && plain.z > v.z + 1.5 && z0 - l.p.pos.z < long - 2.0, "{plain} {v}");
}

#[test]
fn long_jump_from_standing_at_an_edge_is_all_the_speed_at_once() {
    let floor = [slab([-5.0, -2.0, -4.0], [5.0, 0.0, 10.0]), slab([-20.0, -2.0, -300.0], [20.0, 0.0, -10.0])];
    let mut l = Lab::new(&floor, Vec3::new(0.0, 0.05, -3.5));
    assert!(l.p.speed() < 0.1);
    l.input.wish = Vec2::Y;
    l.input.charge = true;
    l.tap_jump();
    assert!(l.did(Trick::LongJump) && l.p.speed() > 14.5, "{}", l.p.speed());
}

/// Back against a tall wall on the +Z side, in the air.
fn back_to_wall(vel: Vec3) -> Lab {
    midair(&[slab([-60.0, -60.0, 1.0], [60.0, 60.0, 5.0])], Vec3::new(0.0, 0.0, 0.2), vel)
}

#[test]
fn wall_slj_goes_where_the_keys_say() {
    for (wish, dir) in [(Vec2::Y, Vec3::NEG_Z), (Vec2::X, Vec3::X), (Vec2::NEG_X, Vec3::NEG_X), (Vec2::new(0.7, 0.7), Vec3::new(0.7, 0.0, -0.7))] {
        let mut l = back_to_wall(Vec3::Y * 2.0);
        l.input.wish = wish;
        l.input.charge = true;
        l.tap_jump();
        assert!(l.did(Trick::Slj), "{wish}: {:?}", l.log);
        let v = Vec3::new(l.p.vel.x, 0.0, l.p.vel.z);
        assert!(v.length() > 12.0 && v.normalize().dot(dir.normalize()) > 0.95, "{wish} went {v}");
        assert!(l.p.vel.y > 5.5);
    }
    // Backwards is into the wall: it goes along or off it instead.
    let mut l = back_to_wall(Vec3::Y * 2.0);
    l.input.wish = Vec2::NEG_Y;
    l.input.charge = true;
    l.tap_jump();
    assert!(l.p.vel.z < 0.0, "{}", l.p.vel);
}

#[test]
fn wall_slj_without_keys_is_pure_height() {
    let mut gains = vec![];
    for vy in [0.0, 5.0, 9.0] {
        let mut l = back_to_wall(Vec3::new(3.0, vy, -2.0));
        l.input.charge = true;
        l.tap_jump();
        assert!(l.did(Trick::Slj));
        assert_eq!((l.p.vel.x, l.p.vel.z), (0.0, 0.0), "straight up means straight up");
        let g = l.tune.gravity_up;
        gains.push((l.p.vel.y.powi(2) - vy * vy) / (2.0 * g));
    }
    println!("height added to a climb at 0, 5 and 9 m/s: {gains:.2?} m");
    assert!(gains.iter().all(|g| (2.3..3.1).contains(g)), "it adds the same height whenever it comes: {gains:.2?}");
}

#[test]
fn wall_slj_needs_charge_air_and_a_wall_behind() {
    let attempt = |charge: bool, yaw: f32, z: f32| {
        let mut l = back_to_wall(Vec3::Y * 2.0);
        l.p.pos.z = z;
        l.input.charge = charge;
        l.input.yaw = yaw;
        l.tap_jump();
        l.did(Trick::Slj)
    };
    assert!(attempt(true, 0.0, 0.2));
    assert!(attempt(true, 0.6, 0.2), "a sloppy angle is fine");
    assert!(!attempt(false, 0.0, 0.2), "no charge");
    assert!(!attempt(true, PI, 0.2), "facing the wall");
    assert!(!attempt(true, 0.0, -2.5), "too far away");
    // One per wall move: it cannot be repeated to fly.
    let mut l = back_to_wall(Vec3::Y * 2.0);
    l.input.charge = true;
    for _ in 0..8 {
        l.tap_jump();
        l.run(0.1);
    }
    assert_eq!(count(&l, Trick::Slj), 1);
}

#[test]
fn a_stray_tap_after_a_boost_does_not_waste_it() {
    // Charge still held with W down, and Up tapped once too often.
    let mut l = Lab::new(&[runway(200.0), slab([-20.0, 0.0, -14.0], [20.0, 90.0, -10.0])], Vec3::new(0.0, 0.05, -9.5));
    l.input = MoveInput { wish: Vec2::Y, charge: true, ..Default::default() };
    assert!(climb_and_boost(&mut l, 0.0, 0.06));
    l.run(0.03);
    l.tap_jump();
    l.run(0.05);
    assert!(l.did(Trick::Wcb) && !l.did(Trick::Slj), "{:?}", l.tricks());
    assert!(l.p.vel.y > 10.0);
}

/// WCB, back to the wall, straight-up SLJ, WCB, wallrun, SLJ. One flat facade.
fn height_combo(glove: Glove) -> (Lab, f32) {
    let mut l = Lab::new(&[runway(200.0), slab([-90.0, 0.0, -14.0], [90.0, 120.0, -10.0])], Vec3::new(0.0, 0.05, -9.5));
    l.p.loadout.glove = glove;
    let mut peak = 0f32;
    let boost = |l: &mut Lab| {
        // Face the wall with Up held until the hands are on, flick, tap.
        l.input = MoveInput { wish: Vec2::Y, pitch: 0.4, ..Default::default() };
        l.tick();
        l.input.jump = true;
        l.until(1.5, |p| p.state == MoveState::WallClimb);
        l.input.jump = false;
        l.run(0.04);
        // Away from the wall, mostly along it.
        (l.input.yaw, l.input.pitch) = (FRAC_PI_2 + 0.1, 1.1);
        l.tick();
        l.input.jump = true;
        l.tick();
        l.input.jump = false;
    };
    let up = |l: &mut Lab| {
        l.input = MoveInput { yaw: PI, pitch: 0.3, charge: true, ..Default::default() };
        l.tap_jump();
    };
    boost(&mut l);
    l.run(0.05);
    up(&mut l);
    assert_eq!(count(&l, Trick::Slj), 1, "{:?} at {}", l.tricks(), l.p.pos);
    l.input = MoveInput::default();
    l.run(0.1);
    boost(&mut l);
    // Near the top of that, along the wall.
    l.input = MoveInput { wish: Vec2::Y, yaw: FRAC_PI_2 - 0.6, ..Default::default() };
    l.until(2.0, |p| p.vel.y < 4.0);
    l.input = MoveInput { wish: Vec2::Y, yaw: FRAC_PI_2 - 0.35, ..Default::default() };
    l.tick();
    l.input.jump = true;
    l.until(1.5, |p| p.state.is_wallrun());
    l.input.yaw = FRAC_PI_2;
    l.input.jump = false;
    // Charge has to come back first: that is what the run is for.
    let tune = l.tune;
    l.until(1.2, |p| p.charge_bar(&tune).1 >= 1.0);
    up(&mut l);
    assert_eq!(count(&l, Trick::Slj), 2, "{:?}", l.tricks());
    l.input = MoveInput::default();
    for _ in 0..300 {
        l.tick();
        peak = peak.max(l.p.pos.y);
    }
    (l, peak)
}

#[test]
fn the_height_combo_scales_a_bare_facade() {
    let (l, bare) = height_combo(Glove::Runner);
    let (_, top) = height_combo(Glove::Radiant);
    println!("height combo: {bare:.1} m bare-handed, {top:.1} m with the best gloves");
    println!("{:?}", l.tricks());
    assert!(bare > 13.0, "{bare}");
    assert!(top > bare + 5.0, "{top}");
}

// --- dropdown ----------------------------------------------------------------------

/// Roof 20 m up. Its +X edge at x = 0 drops to a street 13 m below, with a kerb
/// if asked for, and a rail across the street further along.
fn roof(kerb: bool) -> Vec<Solid> {
    let mut s = vec![
        slab([-14.0, 0.0, -80.0], [0.0, 20.0, 80.0]),
        slab([0.0, 0.0, -80.0], [16.0, 7.0, 80.0]),
        slab([0.0, 7.0, 38.0], [16.0, 7.9, 38.4]),
    ];
    if kerb {
        s.push(slab([-0.4, 19.75, -80.0], [0.06, 20.32, 80.0]));
    }
    s
}

fn press_down(l: &mut Lab) {
    l.input.down = true;
    l.tick();
}

#[test]
fn dropdown_from_standing_still_works_everywhere_near_the_edge() {
    let mut tried = 0;
    for kerb in [false, true] {
        for back in [0.1, 0.3, 0.5, 0.7, 0.9, 1.05] {
            // With a kerb the body cannot stand any closer than this.
            if kerb && back < 0.8 {
                continue;
            }
            for yaw in [0.0, 0.7, FRAC_PI_2, 2.5, PI, -FRAC_PI_2, -0.9] {
                let mut l = Lab::new(&roof(kerb), Vec3::new(-back, 20.05, 0.0));
                l.input.yaw = yaw;
                l.run(0.1);
                assert!(l.p.grounded && l.p.speed() < 0.05);
                l.log.clear();
                press_down(&mut l);
                assert_eq!(l.p.state, MoveState::Dropdown, "kerb {kerb}, {back} m from the edge, looking {yaw}");
                l.input.down = false;
                l.run(0.45);
                // Over the edge, down the wall, still beside it, never caught on it.
                assert!(l.p.pos.y < 19.0 && l.p.pos.x > 0.3 && l.p.pos.x < 0.9, "{} after {back} m", l.p.pos);
                assert!(l.p.vel.y > -11.0, "that is a fall, not a descent: {}", l.p.vel);
                tried += 1;
            }
        }
    }
    println!("{tried} standing dropdowns");
    // Further in, or with nothing to drop from, it is just a crouch.
    for (x, solids) in [(-2.5, roof(false)), (-0.5, vec![slab([-14.0, 0.0, -80.0], [0.0, 20.0, 80.0]), slab([0.0, 0.0, -80.0], [16.0, 18.5, 80.0])])] {
        let mut l = Lab::new(&solids, Vec3::new(x, 20.05, 0.0));
        press_down(&mut l);
        l.run(0.2);
        assert!(!l.did(Trick::Dropdown), "dropped from {x}");
        assert_eq!(l.p.state, MoveState::Idle);
    }
}

#[test]
fn moving_dropdowns_keep_three_quarters_of_the_speed() {
    // Running along the roof at an angle to the edge, walking, and sliding.
    for (angle, kerb) in [(0.35f32, false), (0.7, false), (0.7, true)] {
        let mut l = Lab::new(&roof(kerb), Vec3::new(-9.0, 20.05, 30.0));
        l.input.yaw = -angle; // toward -Z and +X
        l.forward().until(5.0, |p| p.pos.x > -1.1);
        let before = l.p.speed();
        press_down(&mut l);
        assert_eq!(l.p.state, MoveState::Dropdown, "angle {angle}, kerb {kerb}");
        l.input.down = false;
        l.run(0.4);
        let after = l.p.speed();
        println!("dropdown at {:.0} degrees: {before:.1} -> {after:.1} m/s", angle.to_degrees());
        assert!((after / before - 0.75).abs() < 0.06, "{before} -> {after}");
        assert!(l.p.pos.x < 1.0 && l.p.vel.z < 0.0, "left the wall: {} {}", l.p.pos, l.p.vel);
    }
    // Out of a slide toward the edge: Down again.
    let mut l = Lab::new(&roof(false), Vec3::new(-13.0, 20.05, 30.0));
    l.input.yaw = -FRAC_PI_2;
    l.forward().run(0.7);
    press_down(&mut l);
    l.run(0.1);
    assert_eq!(l.p.state, MoveState::Slide);
    l.until(1.0, |p| p.pos.x > -1.6);
    l.input.down = false;
    l.tick();
    press_down(&mut l);
    l.until(0.2, |p| p.state == MoveState::Dropdown);
}

#[test]
fn a_dropdown_straight_off_the_edge_gives_its_speed_back() {
    // Square to the edge there is no "along": the body drops by the wall and the
    // speed comes out on landing.
    let mut l = Lab::new(&[slab([-14.0, 0.0, -80.0], [0.0, 20.0, 80.0]), slab([0.0, 0.0, -80.0], [60.0, 16.5, 80.0])], Vec3::new(-9.0, 20.05, 0.0));
    l.input.yaw = -FRAC_PI_2;
    l.forward().until(3.0, |p| p.pos.x > -1.0);
    let before = l.p.speed();
    press_down(&mut l);
    l.input.down = false;
    assert_eq!(l.p.state, MoveState::Dropdown);
    l.run(0.2);
    assert!(l.p.pos.x < 0.8, "flew off the wall: {}", l.p.pos);
    l.until(2.0, |p| p.grounded);
    l.tick();
    println!("over the edge and on: {before:.1} -> {:.1} m/s", l.p.speed());
    assert!(l.p.speed() > before * 0.7);
}

#[test]
fn dropdown_softens_the_landing_by_seven_and_a_half_metres() {
    // The fall that kills without a dropdown is that much deeper with one.
    let survives = |drop: f32, dropdown: bool| {
        let mut l = Lab::new(&[slab([-14.0, 0.0, -80.0], [0.0, 60.0, 80.0]), slab([0.0, 0.0, -80.0], [30.0, 60.0 - drop, 80.0])], Vec3::new(-0.6, 60.05, 0.0));
        l.input.yaw = -FRAC_PI_2;
        if dropdown {
            press_down(&mut l);
            assert_eq!(l.p.state, MoveState::Dropdown);
        } else {
            l.input.wish = Vec2::Y;
            l.until(2.0, |p| !p.grounded);
        }
        l.input = MoveInput { yaw: -FRAC_PI_2, ..Default::default() };
        l.until(6.0, |p| p.grounded || p.state == MoveState::Dead);
        l.run(0.2);
        l.p.health
    };
    let limit = |dropdown: bool, ok: f32| (30..320).map(|d| d as f32 * 0.1).take_while(|d| survives(*d, dropdown) >= ok).last().unwrap();
    let (plain, dropped) = (limit(false, 100.0), limit(true, 100.0));
    println!("unhurt up to {plain:.1} m, after a dropdown {dropped:.1} m");
    assert!((7.0..8.2).contains(&(dropped - plain)), "{plain} -> {dropped}");
}

#[test]
fn a_rail_drops_faster_and_further() {
    let drop = |left: LeftGear| {
        let mut l = Lab::new(&[slab([-14.0, -100.0, -80.0], [0.0, 20.0, 80.0])], Vec3::new(-0.6, 20.05, 0.0));
        l.p.loadout.left = left;
        press_down(&mut l);
        l.input.down = false;
        l.run(0.5);
        let early = 20.0 - l.p.pos.y;
        let time = 0.5 + l.until(3.0, |p| p.state != MoveState::Dropdown);
        (early, time)
    };
    let (bare, rail) = (drop(LeftGear::None), drop(LeftGear::MagRail));
    println!("in half a second {:.1} m, with a rail {:.1} m; lasts {:.2} s and {:.2} s", bare.0, rail.0, bare.1, rail.1);
    assert!(rail.0 > bare.0 + 0.7 && rail.1 > bare.1 + 0.2);
}

#[test]
fn dropdown_slj_double_wallrun_speed_vault_slide() {
    let mut l = Lab::new(&roof(true), Vec3::new(-0.85, 20.05, 0.0));
    l.p.vault_mode = VaultMode::Speed;
    // Standing at the edge, looking along it.
    press_down(&mut l);
    l.input.down = false;
    l.run(0.25);
    assert_eq!(l.p.state, MoveState::Dropdown);
    // The wall is at the side: charge, Up, along it toward -Z.
    l.input.wish = Vec2::Y;
    l.input.charge = true;
    l.tap_jump();
    l.input.charge = false;
    l.until(0.12, |p| p.state != MoveState::Dropdown);
    assert!(l.did(Trick::Slj), "{:?}", l.tricks());
    l.input.yaw = 0.25;
    l.input.jump = true;
    l.until(1.0, |p| p.state == MoveState::WallrunL);
    l.input.jump = false;
    l.input.yaw = 0.0;
    l.run(0.25);
    // Quickturn: the other arm, back the other way.
    l.input.yaw = PI;
    l.input.quickturn = true;
    l.tick();
    l.input.quickturn = false;
    assert_eq!(l.p.state, MoveState::WallrunR, "{:?}", l.tricks());
    l.run(0.2);
    l.kick(PI + 0.45);
    let dash = l.p.speed();
    assert!(l.did(Trick::DoubleWallrunDash), "{:?}", l.tricks());
    l.input.yaw = PI;
    l.until(3.0, |p| p.vel.y < -19.0);
    l.input.down = true;
    l.until(3.0, |p| p.grounded);
    l.input.down = false;
    l.vaults = true;
    l.until(3.0, |p| p.state == MoveState::Vault);
    l.input.down = true;
    l.until(2.0, |p| p.state == MoveState::Slide);
    println!("{:?}\ndash {dash:.1}, slide {:.1} m/s", l.tricks(), l.p.speed());
    for t in [Trick::Dropdown, Trick::Slj, Trick::Wallrun, Trick::DoubleWallrun, Trick::Roll, Trick::DropdownDash, Trick::Slide] {
        assert!(l.did(t), "{t:?} missing");
    }
    assert!(l.p.speed() > dash, "the chain must end faster than its dash");
    assert_eq!(l.p.health, 100.0);
}

// --- downshift ------------------------------------------------------------------------

/// High above a long floor, moving forward.
fn high(height: f32, vel: Vec3) -> Lab {
    let mut l = Lab::new(&[runway(900.0)], Vec3::new(0.0, 0.05, 0.0));
    l.p = PlayerSim::new(Vec3::Y * height, 0.0);
    l.p.vel = vel;
    l.log.clear();
    l
}

fn press_crouch(l: &mut Lab) {
    l.input.crouch = true;
    l.tick();
}

fn speed_xz(l: &Lab) -> (f32, f32) {
    (l.p.vel.x, l.p.vel.z)
}

#[test]
fn legacy_downshift_needs_no_gear_and_keeps_every_bit_of_speed() {
    assert_eq!(PlayerSim::new(Vec3::ZERO, 0.0).downshift_mode, DownshiftMode::Legacy, "the default");
    // Charge held then Down; charge tapped, then Down within the window.
    for (tap, gap) in [(false, 0.05), (true, 0.0), (true, 0.10), (true, 0.20)] {
        let mut l = high(12.0, Vec3::new(4.0, 3.0, -15.0));
        l.input.charge = true;
        l.tick();
        l.input.charge = !tap;
        l.run(gap);
        let before = speed_xz(&l);
        press_crouch(&mut l);
        assert_eq!(l.p.state, MoveState::Downshift, "tap {tap}, gap {gap}");
        assert!((l.p.vel.y + 24.0).abs() < 0.3, "{}", l.p.vel.y);
        assert_eq!(speed_xz(&l), before, "forward speed must not change at all");
        l.input.crouch = false;
        l.run(0.2);
        assert_eq!(speed_xz(&l), before);
        assert!(l.did(Trick::Downshift) && !l.did(Trick::Coil));
    }
    // Too long after the tap, Crouch is nothing in the air.
    let mut l = high(12.0, Vec3::new(0.0, 3.0, -15.0));
    l.input.charge = true;
    l.tick();
    l.input.charge = false;
    l.run(0.55);
    press_crouch(&mut l);
    assert!(l.tricks().is_empty(), "{:?}", l.tricks());
    // Already falling faster: nothing slows down.
    let mut l = high(60.0, Vec3::new(0.0, -28.0, -9.0));
    l.input.charge = true;
    press_crouch(&mut l);
    assert!(l.did(Trick::Downshift) && l.p.vel.y <= -28.0);
}

#[test]
fn downshift_rolls_into_a_slide_with_nothing_lost() {
    let mut l = high(9.0, Vec3::new(0.0, 0.0, -17.0));
    l.input.wish = Vec2::Y;
    l.input.charge = true;
    press_crouch(&mut l);
    l.input.charge = false;
    l.input.crouch = false;
    l.input.down = true;
    l.until(1.0, |p| p.grounded);
    assert_eq!(l.p.state, MoveState::Roll, "holding Down through the impact");
    assert!(l.p.speed() >= 17.0);
    l.until(0.4, |p| p.state == MoveState::Slide);
    println!("downshift at 17.0 m/s, sliding at {:.1}", l.p.speed());
    assert!(l.p.speed() >= 17.0 && l.p.health == 100.0);
}

#[test]
fn a_downshift_is_judged_by_the_fall_it_replaced() {
    let land = |height: f32, hold: bool| {
        let mut l = high(height, Vec3::new(0.0, 0.0, -12.0));
        l.input.wish = Vec2::Y;
        l.input.charge = true;
        press_crouch(&mut l);
        l.input.charge = false;
        l.input.crouch = false;
        if hold {
            // Down right before the ground: a crisp roll.
            l.until(2.0, |p| p.pos.y / -p.vel.y < 0.07);
        }
        l.input.down = hold;
        l.until(2.0, |p| p.grounded || p.state == MoveState::Dead);
        l.run(0.3);
        (l.p.health, l.p.speed())
    };
    // From a safe height it never hurts, even let go of.
    assert_eq!(land(3.5, false).0, 100.0);
    assert!(land(3.5, false).1 > 10.5);
    // From a deadly one it still needs a roll.
    assert!(land(33.0, false).0 <= 0.0, "{:?}", land(33.0, false));
    let (health, speed) = land(30.0, true);
    assert!(health == 100.0 && speed > 12.0, "{health} {speed}");
}

#[test]
fn legacy_downslam_out_of_a_coil_drops_on_the_spot() {
    let mut l = high(30.0, Vec3::new(0.0, 2.0, -14.0));
    l.input.down = true;
    l.run(0.1);
    assert_eq!(l.p.state, MoveState::Coil);
    l.input.down = false;
    l.input.charge = true;
    l.run(0.05);
    press_crouch(&mut l);
    println!("downslam {:.1} down, 14.0 -> {:.1} m/s forward", l.p.vel.y, l.p.speed());
    assert!(l.did(Trick::Downslam) && !l.did(Trick::Downshift));
    assert!((l.p.vel.y + 32.0).abs() < 0.3);
    assert!((l.p.speed() / 14.0 - 0.3).abs() < 0.03, "{}", l.p.speed());
}

/// Charge, then Crouch, high up, with these keys held.
fn dive(mode: DownshiftMode, leg: LegGear, coil: bool, vel: Vec3, keys: Vec2, yaw: f32) -> Lab {
    let mut l = high(30.0, vel);
    l.p.downshift_mode = mode;
    l.p.loadout.leg = leg;
    (l.input.wish, l.input.yaw) = (Vec2::ZERO, yaw);
    if coil {
        l.input.down = true;
        l.run(0.1);
        l.input.down = false;
    }
    l.input.charge = true;
    l.run(0.02);
    l.input.wish = keys;
    press_crouch(&mut l);
    l
}

#[test]
fn both_downshifts_work_without_gear_unless_boots_are_asked_for() {
    let v = Vec3::new(0.0, 2.0, -14.0);
    for mode in DownshiftMode::ALL {
        let l = dive(mode, LegGear::None, false, v, Vec2::Y, 0.0);
        assert!(!l.p.downshift_boots, "gearless is the default");
        assert!(l.did(Trick::Downshift) && l.p.vel.y < -17.0, "{mode:?}: {:?}", l.tricks());
        // With the stricter rule on, only boots will do.
        for (leg, works) in [(LegGear::None, false), (LegGear::Phase, false), (LegGear::Impact, true)] {
            let mut l = high(30.0, v);
            (l.p.downshift_mode, l.p.downshift_boots, l.p.loadout.leg) = (mode, true, leg);
            l.input.charge = true;
            press_crouch(&mut l);
            assert_eq!((l.did(Trick::Downshift), denied(&l, Denied::Downshift)), (works, !works), "{mode:?} {leg:?}");
            // Settings outlive a respawn.
            l.p.respawn();
            assert!(l.p.downshift_boots && l.p.downshift_mode == mode);
        }
    }
}

#[test]
fn a_legacy_downshift_adds_nothing_and_a_new_one_bursts_forward() {
    let v = Vec3::new(0.0, 2.0, -11.0);
    let legacy = dive(DownshiftMode::Legacy, LegGear::None, false, v, Vec2::Y, 0.0);
    let new = dive(DownshiftMode::New, LegGear::None, false, v, Vec2::Y, 0.0);
    println!("downshift at 11.0 m/s: legacy {:.1} on, {:.1} down; new {:.1} on, {:.1} down", legacy.p.speed(), legacy.p.vel.y, new.p.speed(), new.p.vel.y);
    assert!((legacy.p.speed() - 11.0).abs() < 0.05 && (legacy.p.vel.y + 24.0).abs() < 0.3, "straight down");
    assert!(new.p.speed() > 11.0 + 5.5 && (-19.0..-17.0).contains(&new.p.vel.y), "down and forward");
    // From a hover: all of it is the burst.
    let new = dive(DownshiftMode::New, LegGear::None, false, Vec3::ZERO, Vec2::ZERO, 0.0);
    assert!(new.p.vel.z < -6.0 && new.p.vel.x.abs() < 0.01, "{}", new.p.vel);
    let legacy = dive(DownshiftMode::Legacy, LegGear::None, false, Vec3::ZERO, Vec2::Y, 0.0);
    assert!(legacy.p.speed() < 0.5, "{}", legacy.p.vel);
    // It goes where the keys say, or else where the view points.
    for (keys, yaw, dir) in [(Vec2::X, 0.0, Vec3::X), (Vec2::NEG_X, 0.0, Vec3::NEG_X), (Vec2::ZERO, FRAC_PI_2, Vec3::NEG_X), (Vec2::Y, -FRAC_PI_2, Vec3::X)] {
        let l = dive(DownshiftMode::New, LegGear::None, false, Vec3::ZERO, keys, yaw);
        assert!(l.p.vel.dot(dir) > 6.0, "{keys} looking {yaw} went {}", l.p.vel);
    }
    // No downslam in the new way, coiled or not.
    let l = dive(DownshiftMode::New, LegGear::None, true, v, Vec2::Y, 0.0);
    assert!(l.did(Trick::Downshift) && !l.did(Trick::Downslam) && l.p.speed() > 16.0, "{:?}", l.tricks());
}

#[test]
fn a_new_downshift_launches_into_a_roll_and_a_fast_slide() {
    let end = |mode| {
        let mut l = high(9.0, Vec3::new(0.0, 0.0, -12.0));
        l.p.downshift_mode = mode;
        l.input.wish = Vec2::Y;
        l.input.charge = true;
        press_crouch(&mut l);
        (l.input.charge, l.input.crouch) = (false, false);
        l.run(0.1);
        l.input.down = true;
        l.until(1.0, |p| p.grounded);
        assert_eq!(l.p.state, MoveState::Roll);
        l.until(0.4, |p| p.state == MoveState::Slide);
        assert_eq!(l.p.health, 100.0);
        l.p.speed()
    };
    let (legacy, new) = (end(DownshiftMode::Legacy), end(DownshiftMode::New));
    println!("12.0 m/s, downshift, roll, slide: legacy {legacy:.1}, new {new:.1} m/s");
    assert!(legacy > 12.0 && new > legacy + 3.0);
}

#[test]
fn only_the_new_downshift_can_be_steered() {
    let turned = |mode: DownshiftMode| {
        let mut l = high(20.0, Vec3::new(0.0, 0.0, -14.0));
        l.p.downshift_mode = mode;
        l.input.charge = true;
        press_crouch(&mut l);
        let speed = l.p.speed();
        l.input.wish = Vec2::X;
        l.run(0.3);
        assert!((l.p.speed() - speed).abs() < 0.05, "{}", l.p.speed());
        l.p.vel.x.atan2(-l.p.vel.z)
    };
    assert_eq!(turned(DownshiftMode::Legacy), 0.0);
    let new = turned(DownshiftMode::New);
    assert!((0.2..0.8).contains(&new), "{new}");
}

#[test]
fn a_new_downshift_off_a_cable_multiplies_speed() {
    let zip = Zipline { a: Vec3::new(0.0, 32.0, 0.0), b: Vec3::new(0.0, 22.0, -120.0) };
    let ride = |mode: DownshiftMode, hop: bool| {
        let mut l = Lab::with(&[runway(900.0)], Features::new(vec![], vec![], vec![zip]), Vec3::new(0.0, 0.05, 0.0));
        l.p = PlayerSim::new(Vec3::new(0.0, 29.0, -8.0), 0.0);
        l.p.vel = Vec3::new(0.0, 0.0, -12.0);
        l.p.downshift_mode = mode;
        l.until(1.0, |p| p.state == MoveState::Zipline);
        l.run(1.0);
        if hop {
            l.tap_jump();
            assert_eq!(l.p.state, MoveState::Air);
            l.run(0.1);
        }
        let before = l.p.speed();
        l.input.charge = true;
        press_crouch(&mut l);
        assert!(l.did(Trick::Downshift), "{mode:?} {:?}", l.tricks());
        (before, l.p.speed())
    };
    for hop in [false, true] {
        let (legacy, new) = (ride(DownshiftMode::Legacy, hop), ride(DownshiftMode::New, hop));
        println!("off a cable: legacy {:.1} -> {:.1}, new {:.1} -> {:.1} m/s", legacy.0, legacy.1, new.0, new.1);
        assert!((legacy.1 / legacy.0 - 1.0).abs() < 0.02);
        assert!(new.1 > new.0 * 1.35 + 2.0, "the multiplier and the burst: {new:?}");
    }
}

// --- springboards, slides and the readout ----------------------------------------------

#[test]
fn a_held_jump_springs_off_low_obstacles() {
    let block = |h: f32| slab([-5.0, 0.0, -24.0], [5.0, h, -20.0]);
    // Up at `z`, held or not, into a block that high.
    let run = |h: f32, z: f32, hold: bool, charge: bool| {
        let mut l = Lab::full_speed(&[runway(200.0), block(h)]);
        l.until(3.0, |p| p.pos.z < z);
        l.input.jump = true;
        l.tick();
        l.input.jump = hold;
        l.input.charge = charge;
        let mut peak = 0f32;
        l.until(1.0, |p| p.pos.z < -20.5);
        let v = l.p.speed();
        for _ in 0..80 {
            l.tick();
            peak = peak.max(l.p.pos.y);
        }
        (l, peak, v)
    };
    let (l, peak, _) = run(1.0, -18.9, true, false);
    println!("off a 1 m box: {peak:.1} m");
    // That close the hands do it, further off a foot: either way it goes up.
    assert!(l.did(Trick::MonkeyHop) && peak > 3.4, "{:?} {peak}", l.tricks());
    let run = |hold, charge| run(1.9, -16.6, hold, charge);
    let (held, high, _) = run(true, false);
    let (loose, low, _) = run(false, false);
    println!("springboard {high:.1} m up, without holding {low:.1} m");
    assert!(held.did(Trick::Springboard), "{:?}", held.tricks());
    assert!(!loose.did(Trick::Springboard));
    assert!(high > 4.3 && high > low + 1.2);
    let (dash, _, v) = run(true, true);
    assert!(dash.did(Trick::SpringboardDash), "{:?}", dash.tricks());
    assert!(v > 12.5, "{v}");
}

#[test]
fn rolls_turn_into_full_speed_slides() {
    let course = [slab([-5.0, -12.0, -10.0], [5.0, 12.0, 10.0]), slab([-50.0, -5.0, -400.0], [50.0, 0.0, -10.0])];
    let mut l = Lab::new(&course, Vec3::new(0.0, 12.05, 8.0));
    l.forward().until(4.0, |p| !p.grounded);
    let before = l.p.speed();
    l.until(3.0, |p| p.pos.y < 2.5);
    l.input.down = true;
    l.until(1.0, |p| p.grounded);
    assert_eq!(l.p.state, MoveState::Roll, "{:?}", l.tricks());
    l.until(0.4, |p| p.state == MoveState::Slide);
    assert!(l.p.speed() >= before, "{before} -> {}", l.p.speed());
    // And it answers to the mouse.
    let heading = |l: &Lab| (-l.p.vel.x).atan2(-l.p.vel.z);
    l.input.yaw = 0.8;
    l.run(0.3);
    assert_eq!(l.p.state, MoveState::Slide);
    assert!(heading(&l) > 0.6, "turned only {}", heading(&l));
}

#[test]
fn slide_jumps_go_higher_and_further_with_speed() {
    let jump = |speed: f32, slide: bool| {
        let mut l = Lab::full_speed(&[runway(900.0)]);
        l.p.vel = Vec3::NEG_Z * speed;
        if slide {
            l.input.down = true;
            l.run(0.1);
            assert_eq!(l.p.state, MoveState::Slide);
        }
        l.input.jump = true;
        l.tick();
        l.input = MoveInput { wish: Vec2::Y, ..Default::default() };
        let (z, mut peak) = (l.p.pos.z, 0f32);
        l.until(3.0, |p| {
            peak = peak.max(p.pos.y);
            p.grounded
        });
        assert_eq!(l.did(Trick::SlideJump), slide);
        (peak, z - l.p.pos.z)
    };
    let (plain, slow, fast) = (jump(10.0, false), jump(10.0, true), jump(17.0, true));
    println!("jump {plain:.1?}, slide jump {slow:.1?}, fast slide jump {fast:.1?} (height, distance)");
    assert!(slow.0 > plain.0 * 1.3 && slow.1 > plain.1 * 1.2);
    assert!(fast.0 > slow.0 + 0.5 && fast.1 > slow.1 + 4.0);
}

#[test]
fn vaulting_out_of_a_slide_keeps_the_speed() {
    let rail = slab([-5.0, 0.0, -30.4], [5.0, 0.9, -30.0]);
    let mut l = Lab::full_speed(&[runway(300.0), rail]);
    l.p.vault_mode = VaultMode::Speed;
    l.until(3.0, |p| p.pos.z < -18.0);
    l.p.vel = Vec3::NEG_Z * 17.0;
    l.input.down = true;
    l.vaults = true;
    l.tick();
    let mut entry = 0.0;
    l.until(2.0, |p| {
        if p.state == MoveState::Slide {
            entry = p.speed();
        }
        p.state == MoveState::Vault
    });
    l.until(1.0, |p| p.state == MoveState::Slide);
    println!("slide {entry:.1} m/s, over the rail, slide {:.1} m/s", l.p.speed());
    assert!(l.did(Trick::SpeedVault) && l.p.speed() >= entry);
}

#[test]
fn fall_risk_says_what_the_landing_will_do() {
    let risk = |height: f32| high(height, Vec3::ZERO).p;
    let floor = Lab::new(&[runway(900.0)], Vec3::ZERO);
    let at = |h: f32| risk(h).fall_risk(&floor.world, &floor.tune).unwrap().0;
    assert_eq!(at(3.0), FallRisk::Safe);
    assert_eq!(at(12.0), FallRisk::Safe);
    assert_eq!(at(20.0), FallRisk::Roll);
    assert_eq!(at(40.0), FallRisk::RollOrDie);
    assert_eq!(at(80.0), FallRisk::Deadly);
    assert!(floor.p.fall_risk(&floor.world, &floor.tune).is_none(), "no risk on the ground");
}
