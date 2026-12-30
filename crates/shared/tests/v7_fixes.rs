//! What hand-testing the sixth version brought up, one by one: gloves that went back to bare
//! hands, a glider that climbed on charges, turns through a standstill, a suit that forgave
//! any landing, a way out of deadly falls that nobody could hit, cables that took them for
//! nothing, and gear that should have ended them and did not.

mod common;
use common::*;
use shared::SIM_DT;
use shared::glam::{Vec2, Vec3};
use shared::loadout::*;
use shared::movement::*;
use shared::progress::{MAX_LEVEL, Progress};
use shared::world::*;
use std::f32::consts::{FRAC_PI_2, PI};

fn flat(v: Vec3) -> Vec3 {
    Vec3::new(v.x, 0.0, v.z)
}

fn floor() -> Solid {
    slab([-400.0, -2.0, -400.0], [400.0, 0.0, 400.0])
}

/// Speed down after falling `h` metres from rest, no faster than lying on the air allows.
fn after(h: f32) -> f32 {
    let t = Tuning::default();
    (2.0 * t.gravity_down * h).sqrt().min(t.skydive_flat)
}

// --- 1. gloves ------------------------------------------------------------------------------

/// Onto a wall, round, and off it: what the glove being worn makes of a climb boost.
fn climb_boost(l: &mut Lab) -> Boost {
    l.input = MoveInput { wish: Vec2::Y, ..Default::default() };
    l.p.teleport(Vec3::new(0.0, 0.05, -5.0), 0.0);
    l.run(0.1);
    l.p.last_boost = None;
    l.until(3.0, |p| p.pos.z < -8.6);
    l.input.jump = true;
    l.until(1.0, |p| p.state == MoveState::WallClimb);
    l.input.jump = false;
    (l.input.yaw, l.input.pitch) = (PI, 1.0);
    l.run(0.05);
    l.input.jump = true;
    l.run(0.05);
    l.input.jump = false;
    l.p.last_boost.expect("a boost")
}

fn wall() -> Lab {
    let mut l = Lab::new(&[runway(200.0), slab([-60.0, 0.0, -14.0], [60.0, 80.0, -10.0])], Vec3::new(0.0, 0.05, 0.0));
    l.run(0.1);
    l
}

fn glove(glove: Glove) -> Loadout {
    Loadout { glove, ..Default::default() }
}

#[test]
fn a_glove_counts_from_the_next_moment_and_for_good() {
    let mut l = wall();
    let tune = Tuning::default();
    // Whoever plays at level 12 with the sandbox on, as on the picture that came with this.
    let mut p = Progress { sandbox: true, ..Default::default() };
    while p.level() < 12 {
        p.earn(200);
    }
    assert_eq!((p.level(), p.gear_level()), (12, MAX_LEVEL));
    let mut round = 0;
    let order = [Glove::Adaptive, Glove::Radiant, Glove::Bare, Glove::Celestial, Glove::Adaptive, Glove::Mastery, Glove::Adaptive, Glove::CyberArm, Glove::Runner];
    for sandbox in [true, false, true, false] {
        p.sandbox = sandbox;
        for g in order {
            round += 1;
            (l.p.loadout, l.p.level) = (glove(g), p.gear_level());
            // Known before anything has moved, and as the rules see it a tick later.
            let want = glove(g).perks(p.gear_level());
            assert_eq!(l.p.powers(), want, "{g:?}, sandbox {sandbox}: at once");
            l.tick();
            assert_eq!(l.p.powers(), want, "{g:?}, sandbox {sandbox}: a tick later");
            // Whatever happens on the way: dying, being put back, being sent to a start line,
            // held at a checkpoint.
            match round % 4 {
                0 => {
                    l.p.strike(500.0);
                    assert_eq!(l.p.state, MoveState::Dead);
                    l.run(1.5);
                    assert!(l.p.state != MoveState::Dead);
                }
                1 => l.p.respawn(),
                2 => {
                    l.p.lock_safe = true;
                    l.p.teleport(Vec3::new(3.0, 0.05, -2.0), 1.0);
                    l.run(0.3);
                    l.p.lock_safe = false;
                }
                _ => l.p = l.p.clone(),
            }
            assert_eq!(l.p.powers(), want, "{g:?}, sandbox {sandbox}: after round {round}");
            let b = climb_boost(&mut l);
            let raw_h = boost_height(&tune, b.ms / 1000.0, 1.0, want.climb);
            let height = if g == Glove::CyberArm { raw_h.min(3.4) } else { raw_h };
            assert!((b.height - height).abs() < 0.02, "{g:?}, sandbox {sandbox}, round {round}: {} m, {height} by the glove", b.height);
            assert_eq!(l.p.wcb_charges, want.boosts - 1);
        }
    }
}

#[test]
fn an_adaptive_glove_is_worth_its_level_and_all_of_it_in_the_sandbox() {
    let share = |level: u32| {
        let k = glove(Glove::Adaptive).perks(level);
        ((k.climb * 100.0).round(), (k.wallrun * 100.0).round())
    };
    // The telemetry said 100% / 100% in every one of these cases.
    assert_eq!(share(12), (106.0, 100.0));
    assert_eq!((share(1), share(30)), ((82.0, 86.0), (162.0, 126.0)));
    assert_eq!(share(MAX_LEVEL), (309.0, 178.0));
    assert!((1..=MAX_LEVEL).map(share).collect::<Vec<_>>().windows(2).all(|w| w[1].0 >= w[0].0 && w[1].1 >= w[0].1));
    // And what it is worth on a wall: four metres and a half with a first glove, thrice that
    // with the sandbox on.
    let mut l = wall();
    let first = climb_boost(&mut l).height;
    (l.p.loadout, l.p.level) = (glove(Glove::Adaptive), MAX_LEVEL);
    let best = climb_boost(&mut l).height;
    println!("a crisp boost: {first:.1} m with the first glove, {best:.1} m with the adaptive one in the sandbox");
    assert!(best > first * 3.0);
}

// --- 2. the glider ----------------------------------------------------------------------------

fn gliding(height: f32, speed: f32) -> Lab {
    let mut l = Lab::new(&[floor()], Vec3::new(0.0, 0.05, 0.0));
    l.p.loadout.back = BackGear::Glider;
    l.p.teleport(Vec3::new(0.0, height, 0.0), 0.0);
    l.p.vel = Vec3::new(0.0, -1.0, -speed);
    l.input.back = true;
    l.tick();
    l.input.back = false;
    l.tick();
    assert_eq!(l.p.state, MoveState::Glide, "{:?}", l.log);
    l.log.clear();
    l
}

/// Height at every tick of a glide with the nose held at `pitch`, with Charge pressed every
/// time it is back or not at all.
fn glide(pitch: f32, speed: f32, charge: bool) -> (Vec<f32>, usize, f32) {
    let mut l = gliding(100.0, speed);
    l.input.pitch = pitch;
    let mut path = vec![l.p.pos.y];
    while l.p.state == MoveState::Glide {
        l.input.charge = charge && l.p.charge_bar(&l.tune) == (0.0, 1.0) && !l.input.charge;
        l.tick();
        path.push(l.p.pos.y);
    }
    (path, l.tricks().iter().filter(|t| **t == Trick::GlideBoost).count(), -l.p.pos.z)
}

#[test]
fn charge_never_lifts_the_glider() {
    for pitch in [-0.5f32, -0.2, 0.0, 0.2, 0.5, 0.9, 1.4] {
        for speed in [4.0, 8.0, 14.0, 22.0] {
            let ((with, fired, far), (without, _, near)) = (glide(pitch, speed, true), glide(pitch, speed, false));
            // Not a hand's breadth above the flight that never used it, all the way down.
            let worst = with.iter().zip(&without).map(|(a, b)| a - b).fold(f32::MIN, f32::max);
            assert!(worst < 0.02, "nose at {pitch}, {speed} m/s: {worst:.2} m above the plain glide");
            assert!(fired >= 4, "{fired} charges");
            // Level or slow there is nothing to climb with: down from the first moment on.
            if pitch <= 0.0 || speed <= 8.0 {
                assert!(with.windows(2).all(|w| w[1] <= w[0] + 1e-3), "rose with the nose at {pitch} and {speed} m/s");
            }
            assert!(*with.last().unwrap() < 100.0 - 12.0, "{:?} after ten seconds", with.last());
            assert!(pitch.abs() > 1.0 || far > near + 25.0, "it does carry further: {far:.0} against {near:.0} m");
        }
    }
}

#[test]
fn a_charge_under_the_glider_is_level_bounded_and_has_its_wait() {
    let mut l = gliding(300.0, 12.0);
    l.input.pitch = 0.6;
    l.run(1.0);
    let (vy, before) = (l.p.vel.y, l.p.speed());
    l.input.charge = true;
    l.tick();
    l.input.charge = false;
    assert!(l.p.speed() > before + 4.0 && l.p.vel.y <= vy + 0.02, "{} then {}", before, l.p.vel);
    // Pressed all the time it still comes only as often as Charge does, and tops out.
    let (start, mut most) = (l.t, 0f32);
    l.input.pitch = 0.0;
    while l.p.state == MoveState::Glide {
        l.input.charge = !l.input.charge;
        l.tick();
        most = most.max(l.p.speed());
    }
    let n = l.tricks().iter().filter(|t| **t == Trick::GlideBoost).count();
    println!("{n} charges in {:.1} s, {most:.1} m/s at most", l.t - start);
    assert!((4..=6).contains(&n) && most < 34.0, "{n} {most}");
    // Folding it and opening it again does not make lift of what Charge gave.
    let climb = |charge: bool| {
        let mut l = gliding(300.0, 8.0);
        let mut top = 0f32;
        for _ in 0..6 {
            l.input.charge = charge;
            l.tick();
            l.input.charge = false;
            l.run(0.2);
            for _ in 0..2 {
                l.input.back = true;
                l.tick();
                l.input.back = false;
                l.tick();
            }
            l.input.pitch = 1.0;
            let low = l.p.pos.y;
            for _ in 0..100 {
                l.tick();
                top = top.max(l.p.pos.y - low);
            }
            l.input.pitch = 0.0;
            l.run(0.7);
        }
        top
    };
    assert!(climb(true) < 0.3, "{} m up", climb(true));
}

// --- 3. the downslam ----------------------------------------------------------------------------

#[test]
fn a_downslam_can_be_switched_off() {
    let slam = |allowed: bool| {
        // Rising velocity required to coil in V11a Legacy rules.
        let mut l = midair(&[], Vec3::ZERO, Vec3::new(0.0, 3.0, -12.0));
        l.p.allow_downslam = allowed;
        l.input.down = true;
        l.run(0.1);
        assert_eq!(l.p.state, MoveState::Coil);
        l.input.charge = true;
        l.tick();
        l.input.charge = false;
        l.input.crouch = true;
        l.tick();
        l
    };
    let (on, off) = (slam(true), slam(false));
    assert!(on.did(Trick::Downslam) && !on.did(Trick::Downshift) && on.p.vel.y < -31.0 && on.p.speed() < 5.0, "{:?} {}", on.tricks(), on.p.vel);
    // Then it is the plain one, forward speed and all.
    assert!(!off.did(Trick::Downslam) && off.did(Trick::Downshift) && off.p.state == MoveState::Downshift, "{:?}", off.tricks());
    assert!((-25.0..-23.0).contains(&off.p.vel.y) && off.p.speed() > 11.0, "{}", off.p.vel);
    // A setting, and so nothing a fall or a start line changes.
    let mut l = off;
    l.p.teleport(Vec3::Y * 300.0, 0.0);
    assert!(!l.p.allow_downslam && PlayerSim::new(Vec3::ZERO, 0.0).allow_downslam);
}

// --- 4. the dash off the rail -------------------------------------------------------------------

/// Beside a long wall on the right, 12 m/s along it, with the rail; bounce, then Up `gap`
/// seconds later with the view `yaw` off the wall. How far from the wall it got in a second.
fn bounce_dash(yaw: f32, gap: f32) -> (Lab, Vec<f32>) {
    let wall = slab([1.6, -90.0, -300.0], [6.0, 90.0, 90.0]);
    let mut l = midair(&[wall], Vec3::new(0.85, 0.0, 0.0), Vec3::new(0.0, -1.0, -12.0));
    l.p.loadout.left = LeftGear::MagRail;
    l.input = MoveInput { wish: Vec2::Y, yaw, left: true, ..Default::default() };
    l.tick();
    l.input.left = false;
    l.run(gap);
    l.input.jump = true;
    l.tick();
    l.input.jump = false;
    assert!(l.did(Trick::MagDash), "{:?}", l.tricks());
    let mut away = vec![];
    for _ in 0..120 {
        l.tick();
        away.push(1.6 - l.p.pos.x - 0.35);
    }
    (l, away)
}

#[test]
fn a_dash_off_the_rail_stays_by_the_wall() {
    for yaw in [-0.2f32, -0.1, 0.0, 0.05, 0.1] {
        for gap in [0.02, 0.08, 0.15, 0.25] {
            let (l, away) = bounce_dash(yaw, gap);
            // It was five metres in the first second.
            let (half, one) = (away[59], away[119]);
            assert!(half < 2.6 && one < 3.7, "view {yaw}, {gap} s: {half:.1} m off after half a second, {one:.1} after one");
            assert!(l.p.speed() > 17.0, "as fast as ever: {}", l.p.speed());
        }
    }
    println!("off the wall after half a second and one: {:.1} and {:.1} m", bounce_dash(0.1, 0.1).1[59], bounce_dash(0.1, 0.1).1[119]);
    // The view decides, a little off the wall a little, and straight away from it across the
    // street.
    assert!(bounce_dash(0.3, 0.1).1[59] < 3.2);
    assert!(bounce_dash(1.3, 0.1).1[119] > 9.0);
}

#[test]
fn after_a_dash_off_the_rail_the_wall_is_there_again() {
    // A lean of the view back to it, and it takes the other arm at once.
    for lean in [0.25f32, 0.4, 0.6] {
        let wall = slab([1.6, -90.0, -300.0], [6.0, 90.0, 90.0]);
        let mut l = midair(&[wall], Vec3::new(0.85, 0.0, 0.0), Vec3::new(0.0, -1.0, -12.0));
        l.p.loadout.left = LeftGear::MagRail;
        l.input = MoveInput { wish: Vec2::Y, yaw: 0.1, left: true, ..Default::default() };
        l.tick();
        l.input.left = false;
        l.run(0.08);
        l.tap_jump();
        l.run(0.12);
        l.input.yaw = -lean;
        let mut t = 0.0;
        while l.p.pos.x < 0.75 && t < 1.2 {
            l.tick();
            t += SIM_DT;
        }
        println!("view {lean} rad back to the wall: there after {t:.2} s, {:.1} m lower", 200.0 - l.p.pos.y);
        assert!(t < 0.8, "{} m off still", 1.25 - l.p.pos.x);
        // The rail's own wait is all that keeps the next bounce.
        l.input.yaw = 0.0;
        l.until(1.5, |p| p.left_cooldown() <= 0.0);
        l.p.vel.y = l.p.vel.y.max(-6.0);
        l.input.left = true;
        l.tick();
        assert_eq!(l.tricks().iter().filter(|t| **t == Trick::MagBounce).count(), 2, "{:?}", l.tricks());
    }
}

// --- 5. turning round ------------------------------------------------------------------------------

#[test]
fn the_other_way_is_at_once_on_the_ground() {
    for (one, other) in [(Vec2::Y, Vec2::NEG_Y), (Vec2::NEG_X, Vec2::X), (Vec2::X, Vec2::NEG_X), (Vec2::NEG_Y, Vec2::Y), (Vec2::new(1.0, 1.0), Vec2::new(-1.0, -1.0))] {
        // Keys changed within one tick, or with a gap or both of them held in between, as
        // fingers do it.
        for gap in [0.0f32, 0.03, 0.06, 0.10] {
            let mut l = Lab::new(&[floor()], Vec3::new(0.0, 0.05, 0.0));
            l.input.wish = one;
            l.run(1.5);
            let pace = l.p.speed();
            let way = flat(l.p.vel).normalize();
            assert!(pace > 10.5);
            l.input.wish = Vec2::ZERO;
            l.run(gap);
            l.input.wish = other;
            l.tick();
            let back = -l.p.vel.dot(way);
            assert!(back > pace * 0.97, "{one} to {other}, {gap} s between: {back:.1} of {pace:.1} m/s in the first tick");
            // And no dip after it.
            for _ in 0..30 {
                l.tick();
                assert!(-l.p.vel.dot(way) > pace * 0.97);
            }
        }
    }
}

#[test]
fn a_quickturn_with_the_keys_forward_goes_back_at_once() {
    let mut l = Lab::full_speed(&[runway(200.0)]);
    let pace = l.p.speed();
    l.input.yaw = PI;
    l.input.quickturn = true;
    l.tick();
    assert!(l.p.vel.z > pace * 0.97, "{}", l.p.vel);
}

#[test]
fn the_other_way_is_at_once_in_the_air_too() {
    for (one, other) in [(Vec2::Y, Vec2::NEG_Y), (Vec2::NEG_X, Vec2::X), (Vec2::X, Vec2::NEG_X), (Vec2::NEG_Y, Vec2::Y)] {
        let mut l = midair(&[], Vec3::ZERO, Vec3::ZERO);
        l.input.wish = one;
        l.run(0.5);
        let way = flat(l.p.vel).normalize();
        let pace = l.p.speed();
        l.input.wish = other;
        l.tick();
        assert!(-l.p.vel.dot(way) > pace * 0.55, "{one} to {other}: {}", l.p.vel);
        l.run(0.1);
        assert!(-l.p.vel.dot(way) > pace * 0.95, "{one} to {other}, a tenth later: {}", l.p.vel);
    }
    // Nothing there is slowed to a crawl on the way, whatever the pace of a run.
    for speed in [5.0, 8.0, 10.7] {
        let mut l = midair(&[], Vec3::ZERO, Vec3::new(0.0, 3.0, -speed));
        l.input.wish = Vec2::Y;
        l.run(0.1);
        l.input.wish = Vec2::NEG_Y;
        let mut least = f32::MAX;
        for _ in 0..24 {
            l.tick();
            least = least.min(l.p.speed());
        }
        assert!(least > speed.min(9.0) * 0.55, "{speed}: down to {least}");
    }
}

#[test]
fn slides_and_skydives_are_not_turned_round() {
    let mut l = Lab::full_speed(&[runway(300.0)]);
    l.input.down = true;
    l.run(0.1);
    assert_eq!(l.p.state, MoveState::Slide);
    let v = l.p.vel.z;
    l.input.wish = Vec2::NEG_Y;
    l.run(0.1);
    assert!(l.p.state == MoveState::Slide && l.p.vel.z < v * 0.75, "a slide goes on: {}", l.p.vel);
    // At dash speed the air brakes first, hard, and turns only what legs could run.
    let mut l = midair(&[], Vec3::ZERO, Vec3::new(0.0, 5.0, -26.0));
    l.input.wish = Vec2::Y;
    l.run(0.1);
    l.input.wish = Vec2::NEG_Y;
    l.tick();
    assert!(l.p.vel.z < -24.0, "{}", l.p.vel);
    let t = l.until(1.0, |p| p.vel.z > 5.0);
    assert!((0.1..0.32).contains(&t), "{t}");
}

// --- 6. the wingsuit ---------------------------------------------------------------------------------

fn suited(solids: &[Solid], pos: Vec3, vel: Vec3) -> Lab {
    let mut l = Lab::new(solids, Vec3::new(0.0, 0.05, 0.0));
    l.p.loadout.back = BackGear::Wingsuit;
    l.p.teleport(pos, 0.0);
    l.p.vel = vel;
    l.input = MoveInput { wish: Vec2::Y, back: true, ..Default::default() };
    l.tick();
    l.input.back = false;
    l.tick();
    assert_eq!(l.p.state, MoveState::Wingsuit, "{:?}", l.log);
    l.log.clear();
    l
}

#[test]
fn the_suit_keeps_the_horizon_level() {
    let mut l = suited(&[floor()], Vec3::Y * 800.0, Vec3::new(0.0, -4.0, -30.0));
    let mut turned = 0f32;
    for k in 0..360 {
        l.input.yaw += if k < 120 { 0.04 } else { -0.04 };
        l.tick();
        let side = l.p.vel.dot(Vec3::new(l.p.yaw.cos(), 0.0, -l.p.yaw.sin()));
        turned = turned.max(side.abs());
        assert_eq!(view_lean(l.p.state, side), 0.0);
    }
    assert!(turned > 8.0, "that was no hard turn: {turned}");
}

#[test]
fn falling_in_the_suit_costs_stamina_and_more_the_faster() {
    let spent = |pitch: f32| {
        let mut l = suited(&[floor()], Vec3::Y * 900.0, Vec3::new(0.0, -6.0, -24.0));
        l.input.pitch = pitch;
        let mut last = l.p.back_charge(&l.tune);
        let first = last;
        for k in 0..240 {
            l.tick();
            let now = l.p.back_charge(&l.tune);
            assert!(now < last, "nose at {pitch}: nothing spent in tick {k}, {:.0} m/s down", -l.p.vel.y);
            last = now;
        }
        (first - last, -l.p.vel.y)
    };
    let (level, dive, steep) = (spent(-0.1), spent(-0.7), spent(-1.4));
    println!("two seconds in the suit: level {:.0}%, diving {:.0}% at {:.0} m/s down, head first {:.0}% at {:.0}", level.0 * 100.0, dive.0 * 100.0, dive.1, steep.0 * 100.0, steep.1);
    assert!(dive.0 > level.0 * 1.8 && steep.0 > dive.0 * 1.2 && steep.1 > 40.0);
    // It comes back on the feet, bit by bit, and never by falling.
    let mut l = suited(&[floor()], Vec3::Y * 400.0, Vec3::new(0.0, -6.0, -24.0));
    l.run(2.0);
    let left = l.p.back_charge(&l.tune);
    l.input.back = true;
    l.tick();
    l.input.back = false;
    l.run(1.0);
    assert_eq!(l.p.back_charge(&l.tune), left, "folded and falling it stays as it is");
    l.p.teleport(Vec3::Y * 0.05, 0.0);
    l.run(0.05);
    let mut last = l.p.back_charge(&l.tune);
    for _ in 0..12 {
        l.run(0.05);
        assert!(l.p.back_charge(&l.tune) >= last && l.p.back_charge(&l.tune) < last + 0.03);
        last = l.p.back_charge(&l.tune);
    }
}

/// Come down in the suit from `height` with the nose held at `dive`, pulling up to level once
/// `flare` metres are left. Roll `roll` seconds before the ground.
fn touch_down(height: f32, dive: f32, flare: f32, roll: Option<f32>, worn: Loadout) -> Lab {
    let mut l = Lab::new(&[floor()], Vec3::new(0.0, 0.05, 0.0));
    l.p.loadout = Loadout { back: BackGear::Wingsuit, ..worn };
    l.p.teleport(Vec3::Y * height, 0.0);
    l.p.vel = Vec3::new(0.0, -8.0, -20.0);
    l.input = MoveInput { wish: Vec2::Y, back: true, ..Default::default() };
    l.tick();
    l.input.back = false;
    l.input.pitch = dive;
    for _ in 0..4000 {
        let y = l.p.pos.y;
        if y < flare {
            // Nose up until it is level, then held there and let down gently.
            l.input.pitch = if l.p.vel.y < -4.0 { 0.35 } else { -0.12 };
        }
        l.input.down = roll.is_some_and(|r| y < -l.p.vel.y * r);
        l.tick();
        if l.p.grounded || l.p.state == MoveState::Dead {
            break;
        }
    }
    l.run(0.3);
    l
}

#[test]
fn a_landing_in_the_suit_is_as_hard_as_it_comes_in() {
    let bare = Loadout::default();
    // Pulled up in time: on the feet and running, and nothing hurts.
    let l = touch_down(60.0, -0.7, 26.0, None, bare);
    assert!(l.p.health == 100.0 && l.p.speed() > 9.0 && l.p.state != MoveState::Dead, "{} {:?}", l.p.health, l.p.state);
    // Flown straight into the ground from high up: dead, as from any such fall.
    let l = touch_down(140.0, -1.3, 0.0, None, bare);
    assert!(l.log.contains(&MoveEvent::Died), "{} {:?}", l.p.health, l.log);
    // From less high it hurts by how fast it came down.
    let hurt: Vec<f32> = [18.0, 24.0, 30.0].iter().map(|h| touch_down(*h, -1.1, 0.0, None, bare).p.health).collect();
    println!("nose down from 18, 24 and 30 m: {hurt:?} health left");
    assert!(hurt[0] > hurt[1] && hurt[1] > hurt[2] && hurt[1] < 95.0, "{hurt:?}");
    // What helps after any fall helps after this one: a roll in time, boots, a mat.
    let l = touch_down(24.0, -1.1, 0.0, Some(0.07), bare);
    assert!(l.p.health == 100.0 && l.log.iter().any(|e| matches!(e, MoveEvent::Rolled(r) if r.grade == RollGrade::Crisp)), "{} {:?}", l.p.health, l.log);
    let boots = touch_down(24.0, -1.1, 0.0, None, Loadout { leg: LegGear::Impact, ..bare }).p.health;
    assert!(boots > hurt[1] + 15.0 && boots > 85.0, "{boots} with boots, {} without", hurt[1]);
    let mut l = suited(&[floor()], Vec3::Y * 90.0, Vec3::new(0.0, -30.0, -10.0));
    l.features = Features::new(vec![], vec![LandingMat { pos: Vec3::ZERO, half: Vec2::splat(300.0) }], vec![]);
    l.input.pitch = -1.3;
    l.until(8.0, |p| p.grounded);
    l.run(0.3);
    assert!(l.p.health == 100.0 && l.log.contains(&MoveEvent::MatLanding), "{}", l.p.health);
}

#[test]
fn an_empty_suit_is_a_fall() {
    let mut l = suited(&[floor()], Vec3::Y * 420.0, Vec3::new(0.0, -10.0, -20.0));
    l.input.pitch = -0.6;
    l.until(14.0, |p| p.state != MoveState::Wingsuit);
    let (y, left) = (l.p.pos.y, l.p.back_charge(&l.tune));
    assert!(y > 40.0 && left < 0.01, "ran out at {y:.0} m, {left}");
    l.until(12.0, |p| p.grounded || p.state == MoveState::Dead);
    l.run(0.2);
    assert!(l.log.contains(&MoveEvent::Died), "{:?}", l.log);
    // The danger is on the display while still in the suit.
    let l = suited(&[floor()], Vec3::Y * 300.0, Vec3::new(0.0, -34.0, -6.0));
    assert!(l.p.fall_bar(&l.tune).is_some() && l.p.fall_risk(&l.world, &l.tune).unwrap().0 > FallRisk::Safe);
    let l = suited(&[floor()], Vec3::Y * 300.0, Vec3::new(0.0, -5.0, -26.0));
    assert!(l.p.fall_bar(&l.tune).is_none() && l.p.fall_risk(&l.world, &l.tune).unwrap().0 == FallRisk::Safe);
}

// --- 7. out of a deadly fall by the winch -------------------------------------------------------------

/// Fall `height` metres beside a wall `off` metres away; then, with the ground still 30 m off,
/// look `down` below level and `toward` the wall and tap the winch; then Up `press` seconds
/// from the moment the crosshair says it. `None` never presses.
fn save(height: f32, off: f32, down: f32, toward: f32, press: Option<f32>) -> Lab {
    let wall = slab([0.0, 0.0, -900.0], [20.0, 400.0, 900.0]);
    let at = Vec3::new(-off - 0.35, 0.0, 0.0);
    // First without a press, to learn when the moment is, then again with one.
    let go = |when: Option<f32>| {
        let mut l = Lab::new(&[floor(), wall], Vec3::new(-40.0, 0.05, 0.0));
        l.p.loadout.left = LeftGear::Grappler;
        l.p.teleport(at + Vec3::Y * (height + 30.0), 0.0);
        l.p.vel = Vec3::new(0.0, 0.0, -7.0);
        l.input = MoveInput { wish: Vec2::Y, ..Default::default() };
        l.until(9.0, |p| p.pos.y < 30.0);
        let fell = -l.p.vel.y;
        assert!((fell - after(height)).abs() < 1.5 && fell > l.tune.lethal_impact, "{fell} after {height}");
        (l.input.yaw, l.input.pitch) = (-toward, -down);
        l.input.left = true;
        l.tick();
        l.input.left = false;
        let (start, mut open) = (l.t, None);
        for _ in 0..600 {
            let t = l.t - start;
            l.input.jump = when.is_some_and(|w| t >= w && t < w + 0.05);
            l.tick();
            if open.is_none() && l.p.save_cue(&l.tune).is_some_and(|k| k.1) {
                open = Some(l.t - start);
            }
            if l.p.state == MoveState::Dead || l.did(Trick::GrappleCancel) {
                break;
            }
        }
        (l, open)
    };
    let (plain, open) = go(None);
    match (press, open) {
        (None, _) => plain,
        (Some(d), Some(t)) => go(Some(t + d)).0,
        (Some(d), None) => go(Some(0.4 + d)).0,
    }
}

const FALLS: [f32; 3] = [50.0, 80.0, 150.0];

#[test]
fn a_well_timed_grapple_ends_a_deadly_fall_from_any_height() {
    for height in FALLS {
        for off in [2.0, 5.0, 8.0, 11.0] {
            for down in [0.10f32, 0.25, 0.40] {
                for toward in [0.6f32, 0.9, 1.2] {
                    // Out of reach is out of reach, but not in this list.
                    let reach = off / (toward.sin() * down.cos());
                    if reach > 14.0 {
                        continue;
                    }
                    let l = save(height, off, down, toward, Some(0.02));
                    assert!(l.did(Trick::GrappleCancel) && l.p.state.is_wallrun(), "{height} m, wall {off} m off, aimed {down} down and {toward} over: {:?} {:?} {}", l.p.state, l.tricks(), l.p.pos);
                    assert!(l.p.health == 100.0 && l.p.vel.y > -3.0 && l.p.speed() > 7.0, "{}", l.p.vel);
                }
            }
        }
    }
}

#[test]
fn the_moment_is_a_fifth_of_a_second_wide_and_no_wider() {
    for height in FALLS {
        let hits: Vec<bool> = (-30..=30).map(|k| save(height, 6.0, 0.25, 0.8, Some(k as f32 * 0.01)).did(Trick::GrappleCancel)).collect();
        let wide = hits.iter().filter(|h| **h).count() as f32 * 10.0;
        let runs = hits.windows(2).filter(|w| w[0] != w[1]).count();
        println!("{height:>4} m  {}  {wide:.0} ms", hits.iter().map(|h| if *h { '#' } else { '.' }).collect::<String>());
        assert!((180.0..=240.0).contains(&wide), "{wide} ms from {height} m");
        assert_eq!(runs, 2, "one window without holes");
    }
}

#[test]
fn a_mistimed_grapple_does_not() {
    for height in FALLS {
        for (press, why) in [(None, "never pressed"), (Some(-0.28), "far too early"), (Some(0.30), "too late")] {
            let mut l = save(height, 6.0, 0.25, 0.8, press);
            l.input.jump = false;
            l.input.wish = Vec2::ZERO;
            for _ in 0..900 {
                if l.p.state == MoveState::Dead {
                    break;
                }
                l.tick();
            }
            assert!(l.log.contains(&MoveEvent::Died) && !l.did(Trick::GrappleCancel), "{height} m, {why}: {:?} {} {:?}", l.p.state, l.p.health, l.tricks());
        }
    }
}

#[test]
fn a_badly_aimed_grapple_does_not_either() {
    for height in FALLS {
        // Level or up: it leaves the fall what it was.
        for down in [0.0f32, -0.3, -0.8] {
            for press in [0.0, 0.1, 0.2] {
                let mut l = save(height, 6.0, down, 0.8, Some(press));
                l.until(6.0, |p| p.state == MoveState::Dead || p.grounded);
                l.run(0.2);
                assert!(!l.did(Trick::GrappleCancel) && l.log.contains(&MoveEvent::Died), "{height} m, {down} down: {:?}", l.tricks());
            }
        }
        // Far too steep: into the ground. Away from the wall: into nothing.
        for (down, toward) in [(1.1f32, 0.8f32), (0.25, -1.2)] {
            let mut l = save(height, 6.0, down, toward, Some(0.0));
            l.until(6.0, |p| p.state == MoveState::Dead || p.grounded);
            l.run(0.2);
            assert!(!l.did(Trick::GrappleCancel) && l.log.contains(&MoveEvent::Died), "{height} m, {down} down, {toward} over: {:?}", l.tricks());
        }
    }
}

// --- 8. cables ------------------------------------------------------------------------------------------

/// Fall `height` metres onto a cable, with Down pressed `ready` seconds before it is caught.
fn onto_a_cable(height: f32, ready: Option<f32>, worn: Loadout) -> Lab {
    let zip = Zipline { a: Vec3::new(0.0, 32.0, 30.0), b: Vec3::new(0.0, 24.0, -60.0) };
    let mut l = Lab::new(&[floor()], Vec3::new(0.0, 0.05, 90.0));
    l.features = Features::new(vec![], vec![], vec![zip]);
    l.p.loadout = worn;
    let hang = 32.0 - 8.0 / 3.0 - ZIP_HANG;
    l.p.teleport(Vec3::new(0.0, hang + height, 0.0), 0.0);
    l.log.clear();
    // The hands find it from a stretch away.
    for _ in 0..2000 {
        let v = -l.p.vel.y;
        let left = (l.p.pos.y - hang - 1.3) / v.max(0.1);
        l.input.down = ready.is_some_and(|r| left < r && left > r - 0.05);
        l.tick();
        if l.p.state == MoveState::Zipline || l.p.state == MoveState::Dead || l.p.pos.y < hang - 6.0 {
            break;
        }
    }
    l
}

#[test]
fn a_hard_fall_onto_a_cable_hurts_like_the_ground() {
    let bare = Loadout::default();
    let tune = Tuning::default();
    // An ordinary one costs nothing.
    for h in [2.0, 6.0, 11.0] {
        let l = onto_a_cable(h, None, bare);
        assert!(l.p.state == MoveState::Zipline && l.p.health == 100.0 && l.did(Trick::Zipline), "{h} m: {:?} {}", l.p.state, l.p.health);
    }
    // One that would have hurt on the ground hurts here, by as much.
    for h in [18.0, 22.0, 26.0] {
        let l = onto_a_cable(h, None, bare);
        let v = (2.0 * tune.gravity_down * (h - 1.3)).sqrt();
        let want = 100.0 - PlayerSim::new(Vec3::ZERO, 0.0).fall_damage(v, 0.0, &tune);
        println!("{h} m onto a cable: {:.0} health left, {want:.0} on the ground", l.p.health);
        assert!(l.p.state == MoveState::Zipline && (l.p.health - want).abs() < 6.0 && l.p.health < 90.0, "{h} m: {:?} {} for {want}", l.p.state, l.p.health);
        assert!(l.log.contains(&MoveEvent::Denied(Denied::Catch)), "and it says why");
    }
    // One that would have killed kills.
    for h in [36.0, 60.0, 120.0] {
        let l = onto_a_cable(h, None, bare);
        assert!(l.p.state == MoveState::Dead && l.log.contains(&MoveEvent::Died), "{h} m: {:?} {}", l.p.state, l.p.health);
    }
}

#[test]
fn down_right_before_the_cable_takes_any_fall() {
    for h in [18.0, 36.0, 60.0, 120.0] {
        for ready in [0.05, 0.15, 0.30] {
            let mut l = onto_a_cable(h, Some(ready), Loadout::default());
            assert!(l.p.state == MoveState::Zipline && l.p.health == 100.0, "{h} m, {ready} s before: {:?} {}", l.p.state, l.p.health);
            // And nothing of it is left for later.
            l.input.down = false;
            l.run(0.3);
            assert_eq!(l.p.health, 100.0);
        }
        // Long before does not count: this is a matter of timing.
        let l = onto_a_cable(h, Some(0.55), Loadout::default());
        assert!(l.p.health < 100.0, "{h} m: {}", l.p.health);
    }
    // One's own cables are cables. The arm key does not get round it, nor does the winch.
    let zip = Zipline { a: Vec3::new(0.0, 32.0, 30.0), b: Vec3::new(0.0, 24.0, -60.0) };
    for (city, key) in [(false, false), (true, true), (false, true)] {
        let mut l = Lab::new(&[floor()], Vec3::new(0.0, 0.05, 90.0));
        if city {
            l.features = Features::new(vec![], vec![], vec![zip]);
        } else {
            l.p.other_lines = vec![zip];
        }
        l.p.teleport(Vec3::new(if key { 2.0 } else { 0.0 }, 90.0, 0.0), 0.0);
        for _ in 0..1200 {
            l.input.left = key && l.p.pos.y < 30.5 && !l.input.left;
            l.tick();
            if l.p.state == MoveState::Dead {
                break;
            }
        }
        assert!(l.log.contains(&MoveEvent::Died) && l.p.pos.y > 20.0, "city {city}, key {key}: {:?} at {}", l.p.state, l.p.pos);
    }
}

// --- 9. thrusters and phase boots ---------------------------------------------------------------------------

/// Drop from `height` in open air, do `act` once only `left` metres remain, and go on until
/// the feet are on the ground, without a roll.
fn drop_and(worn: LegGear, height: f32, left: f32, mut act: impl FnMut(&mut Lab)) -> Lab {
    let mut l = Lab::new(&[floor()], Vec3::new(0.0, 0.05, 0.0));
    l.p.loadout.leg = worn;
    l.p.thrusters_key = true;
    l.p.teleport(Vec3::Y * height, 0.0);
    l.p.vel = Vec3::new(0.0, 0.0, -4.0);
    l.log.clear();
    // Not deeper than asked: the next tick would be past it.
    l.until(12.0, |p| p.pos.y + p.vel.y * SIM_DT * 1.2 < left);
    act(&mut l);
    l.until(6.0, |p| p.grounded || p.state == MoveState::Dead);
    l.run(0.4);
    l
}

#[test]
fn thrusters_preserve_fall_damage_unless_rolled() {
    // 26 m drop is lethal without a roll, survivable with a crisp Landing Roll.
    let height = 26.0;
    let unrolled = drop_and(LegGear::Thrusters, height, 3.0, |l| {
        assert!(-l.p.vel.y > 18.0);
        l.input.leg = true;
        l.tick();
        l.input.leg = false;
        assert!(l.did(Trick::JetJump) && l.p.vel.y > 0.0, "{:?} {}", l.tricks(), l.p.vel);
    });
    assert!(unrolled.p.health < 100.0 || unrolled.log.contains(&MoveEvent::Died), "unrolled Thrust Jump must deal real fall damage: hp={} {:?}", unrolled.p.health, unrolled.log);

    // Same drop + Thrust Jump + crisp timed Landing Roll survives cleanly!
    let mut rolled = Lab::new(&[floor()], Vec3::new(0.0, 0.05, 0.0));
    rolled.p.loadout.leg = LegGear::Thrusters;
    rolled.p.thrusters_key = true;
    rolled.p.teleport(Vec3::Y * height, 0.0);
    rolled.p.vel = Vec3::new(0.0, 0.0, -6.0);
    rolled.until(12.0, |p| p.pos.y + p.vel.y * SIM_DT * 1.2 < 3.0);
    rolled.input.leg = true;
    rolled.tick();
    rolled.input.leg = false;
    assert!(rolled.did(Trick::JetJump) && rolled.p.vel.y > 0.0);
    // Wait until descending close to ground, then press Down for a crisp Roll.
    rolled.until(6.0, |p| p.grounded || (p.vel.y < -2.0 && p.pos.y < 1.2));
    rolled.input.down = true;
    rolled.until(4.0, |p| p.grounded || p.state == MoveState::Dead);
    rolled.input.down = false;
    rolled.run(0.4);
    assert!(!rolled.log.contains(&MoveEvent::Died) && rolled.p.health == 100.0, "timed Roll after Thrust Jump must survive: hp={} {:?}", rolled.p.health, rolled.log);

    // With Crouch and Up chord, Thrust Jump still fires and still carries real fall damage unrolled.
    let chord = drop_and(LegGear::Thrusters, height, 3.0, |l| {
        l.p.thrusters_key = false;
        l.input.crouch = true;
        l.tap_jump();
        l.input.crouch = false;
        assert!(l.did(Trick::JetJump), "{:?}", l.tricks());
    });
    assert!(chord.p.health < 100.0 || chord.log.contains(&MoveEvent::Died));
    // And not at all, it is the fall it was.
    assert!(drop_and(LegGear::Thrusters, 40.0, 3.0, |_| {}).log.contains(&MoveEvent::Died));
}

#[test]
fn a_blink_leaves_the_fall_behind() {
    for height in [40.0, 60.0, 90.0, 200.0] {
        for left in [0.7, 1.4, 3.0, 8.0, 16.0] {
            // Straight down at the ground, ahead, level and up.
            for pitch in [-1.5f32, -1.0, -0.4, 0.0, 0.6] {
                let l = drop_and(LegGear::Phase, height, left, |l| {
                    l.input.pitch = pitch;
                    l.input.leg = true;
                    l.tick();
                    l.input.leg = false;
                    l.tick();
                    assert!(l.did(Trick::Blink), "{height} m, {left} m up, {pitch}: {:?} at {}", l.log, l.p.pos);
                    // Where one arrives there is a fall again, if there is room for one. What
                    // is judged is that one.
                    l.input.down = l.p.pos.y > 13.0;
                });
                let up = l.log.iter().any(|e| matches!(e, MoveEvent::Blink { to, .. } if to.y > 12.5));
                assert!(up || l.p.health == 100.0, "{height} m, {left} m up, {pitch}: {} {:?}", l.p.health, l.log);
                assert!(!l.log.contains(&MoveEvent::Died), "{height} m, {left} m up, {pitch}: {:?}", l.log);
            }
        }
    }
}

#[test]
fn nothing_is_owed_after_phase_and_thrusters_preserve_debt() {
    // Phase Blink leaves any winch debt behind; Pulse Thrusters preserve accumulated fall debt.
    for worn in [LegGear::Thrusters, LegGear::Phase] {
        let wall = slab([4.0, 0.0, -300.0], [20.0, 200.0, 300.0]);
        let mut l = Lab::new(&[floor(), wall], Vec3::new(0.0, 0.05, 0.0));
        (l.p.loadout.left, l.p.loadout.leg, l.p.thrusters_key) = (LeftGear::Grappler, worn, true);
        l.p.teleport(Vec3::new(-3.0, 90.0, 0.0), 0.0);
        l.p.vel = Vec3::new(0.0, 0.0, -8.0);
        l.until(6.0, |p| p.pos.y < 32.0);
        l.input = MoveInput { wish: Vec2::Y, yaw: -0.8, pitch: -0.25, left: true, ..Default::default() };
        l.tick();
        l.input.left = false;
        l.run(0.8);
        // Off the wall it has led to, and out into the open.
        l.input.yaw = FRAC_PI_2;
        l.run(0.1);
        l.input.leg = true;
        l.tick();
        l.input.leg = false;
        l.tick();
        assert!(l.did(Trick::JetJump) || l.did(Trick::Blink), "{:?} {:?}", l.p.state, l.tricks());
        // A wall is a wall again, and Phase clears debt while Thrusters keep any debt owed.
        l.input = MoveInput { yaw: FRAC_PI_2, ..Default::default() };
        l.until(6.0, |p| p.grounded || -p.vel.y > 22.0);
        if worn == LegGear::Phase {
            assert!(!l.log.contains(&MoveEvent::Died) && l.p.health == 100.0);
        } else {
            assert!(l.did(Trick::JetJump));
        }
    }
}

// --- walls and edges without anything to catch on ------------------------------------------------------------

mod city {
    use super::*;
    use shared::bot::Bot;
    use shared::city::{Building, City};
    use shared::rng::Rng;
    use shared::{BoxWorld, CollisionWorld, DEFAULT_SEED};
    use std::sync::OnceLock;

    fn city() -> &'static (City, BoxWorld) {
        static C: OnceLock<(City, BoxWorld)> = OnceLock::new();
        C.get_or_init(|| {
            let c = City::generate(DEFAULT_SEED);
            let w = c.world();
            (c, w)
        })
    }

    fn parallel<T: Sync, R: Send>(jobs: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
        let next = std::sync::atomic::AtomicUsize::new(0);
        let n = std::thread::available_parallelism().map_or(4, |n| n.get());
        let mut out: Vec<(usize, R)> = std::thread::scope(|s| {
            let hands: Vec<_> = (0..n)
                .map(|_| {
                    s.spawn(|| {
                        let mut got = vec![];
                        while let Some((i, j)) = { let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed); jobs.get(i).map(|j| (i, j)) } {
                            got.push((i, f(j)));
                        }
                        got
                    })
                })
                .collect();
            hands.into_iter().flat_map(|h| h.join().unwrap()).collect()
        });
        out.sort_by_key(|o| o.0);
        out.into_iter().map(|o| o.1).collect()
    }

    /// A side of a house: its middle, the way out of it, along it, and half its length.
    fn side(b: &Building, k: usize) -> (Vec3, Vec3, Vec3, f32) {
        let (c, half) = (b.center(), (b.max - b.min) * 0.5);
        let n = [Vec3::X, Vec3::Z, Vec3::NEG_X, Vec3::NEG_Z][k];
        let along = Vec3::new(-n.z, 0.0, n.x);
        (Vec3::new(c.x, 0.0, c.y) + n * Vec3::new(half.x, 0.0, half.y), n, along, if k.is_multiple_of(2) { half.y } else { half.x })
    }

    #[test]
    fn nothing_solid_stands_out_of_a_facade() {
        let (c, _) = city();
        // What may: ways up and across, and what a setting takes away.
        let rest: Vec<(Vec3, Vec3, Solid)> = c.solids.iter().filter(|s| s.collides() && !s.clutter() && !matches!(s.role, Role::Ground | Role::Building | Role::Route)).map(|s| (s.aabb().0, s.aabb().1, *s)).collect();
        let mut bad = vec![];
        for (i, b) in c.buildings.iter().enumerate() {
            for (lo, hi, s) in &rest {
                // In a skin of a metre and a half round the walls, or on the first half metre
                // of roof: neither coping nor kerb nor frame.
                let near = lo.x < b.max.x + 1.5 && hi.x > b.min.x - 1.5 && lo.z < b.max.y + 1.5 && hi.z > b.min.y - 1.5;
                let inside = lo.x > b.min.x + 0.5 && hi.x < b.max.x - 0.5 && lo.z > b.min.y + 0.5 && hi.z < b.max.y - 0.5;
                // Rooms are inside, all of them.
                let inside = inside || matches!(s.part, Part::Shell(_) | Part::Inside(_)) && lo.x >= b.min.x && hi.x <= b.max.x && lo.z >= b.min.y && hi.z <= b.max.y;
                if near && !inside && hi.y > 3.0 && lo.y < b.roof + 0.6 {
                    bad.push(format!("house {i}: {:?} {:?} at {}", s.role, s.surface, s.center));
                }
            }
        }
        assert!(bad.is_empty(), "{} things: {:#?}", bad.len(), &bad[..bad.len().min(8)]);
        // And of what is only drawn, trim lies flush: whoever runs along sees no foot in it.
        let trim = c.solids.iter().filter(|s| s.role == Role::Decor && s.half.y < 0.3 && s.half.x > 6.0 && s.half.z > 6.0 && matches!(s.surface, Surface::White | Surface::Concrete));
        for s in trim {
            let house = c.buildings.iter().find(|b| (b.center().x - s.center.x).abs() < 0.01 && (b.center().y - s.center.z).abs() < 0.01);
            if let Some(b) = house.filter(|b| b.tower.is_none()) {
                assert!(s.half.x - (b.max.x - b.min.x) * 0.5 < 0.08, "{s:?}");
            }
        }
    }

    #[test]
    fn a_hundred_facades_are_run_along_without_a_snag() {
        let (c, w) = city();
        let mut r = Rng::new(77);
        let mut jobs = vec![];
        // Sides with nothing built out over them, at any height.
        while jobs.len() < 100 {
            let b = &c.buildings[r.below(c.buildings.len())];
            let (o, n, along, half) = side(b, r.below(4));
            let y = r.range(5.0, b.roof - 2.4);
            let along = if r.chance(0.5) { along } else { -along };
            let from = o - along * (half - 1.0) + n * 0.42 + Vec3::Y * y;
            let len = half * 2.0 - 2.0;
            let wide = Capsule { radius: 0.35, height: 1.8 };
            if y > 5.0 && w.cast_capsule(wide, from + n * 0.6 - Vec3::Y * 0.6, along, len).is_none() && w.cast_capsule(wide, from + n * 0.6 + Vec3::Y * 0.4, along, len).is_none() && !w.overlaps(wide, from + n * 0.6) && w.cast_ray(from, Vec3::NEG_Y, 2.0).is_none() {
                jobs.push((from, n, along, len));
            }
        }
        let bad: Vec<String> = parallel(&jobs, |&(from, n, along, len)| {
            let tune = Tuning::default();
            let yaw = yaw_of(along);
            let mut p = PlayerSim::new(from, yaw);
            p.loadout.left = LeftGear::MagRail;
            p.vel = along * 13.0;
            let mut i = MoveInput { yaw, wish: Vec2::Y, ..Default::default() };
            // A tick in the air, then Up.
            for k in 0..12 {
                i.jump = k > 8;
                p.step(&i, w, &c.features, &tune, SIM_DT);
            }
            i.jump = false;
            if p.state == MoveState::Truss {
                return None;
            }
            if !p.state.is_wallrun() {
                return Some(format!("no run at {from} along {along}: {:?} {}", p.state, p.vel));
            }
            // Let the feet settle on the wall.
            for _ in 0..24 {
                p.step(&i, w, &c.features, &tune, SIM_DT);
            }
            let (y, off, mut last) = (p.pos.y, p.pos.dot(n), p.speed());
            while (p.pos - from).dot(along) < len - 1.6 && p.state.is_wallrun() {
                p.step(&i, w, &c.features, &tune, SIM_DT);
                let v = p.speed();
                // Bleeding evenly, dead level, and not a hair in or out.
                if last - v > 0.12 || (p.pos.y - y).abs() > 1e-3 || (p.pos.dot(n) - off).abs() > 2e-3 || p.vel.dot(along) < 6.0 {
                    return Some(format!("snagged at {} along {along}: {last:.2} then {v:.2} m/s, {:.4} m up, {:.4} m off", p.pos, p.pos.y - y, p.pos.dot(n) - off));
                }
                last = v;
            }
            None
        })
        .into_iter()
        .flatten()
        .collect();
        assert!(bad.is_empty(), "{} of 100: {:#?}", bad.len(), &bad[..bad.len().min(6)]);
    }

    #[test]
    fn a_hundred_roof_edges_are_run_and_slid_along_without_a_bump() {
        let (c, w) = city();
        let mut r = Rng::new(78);
        let mut jobs = vec![];
        while jobs.len() < 100 {
            let b = &c.buildings[r.below(c.buildings.len())];
            let (o, n, along, half) = side(b, r.below(4));
            let along = if r.chance(0.5) { along } else { -along };
            // Half a foot over the edge, or up to a step from it.
            let from = o - along * (half - 1.0) - n * r.range(0.05, 0.9) + Vec3::Y * (b.roof + 0.02);
            let len = half * 2.0 - 2.0;
            // Bridges end on roofs and mats lie on them: those are for the next test.
            let (a, z) = (from.min(from + along * len) - Vec3::new(0.6, 0.2, 0.6), from.max(from + along * len) + Vec3::new(0.6, 2.0, 0.6));
            let free = c.solids.iter().filter(|s| s.collides() && s.role != Role::Building).all(|s| {
                let (lo, hi) = s.aabb();
                lo.cmpgt(z).any() || hi.cmplt(a).any()
            });
            if free {
                jobs.push((from, along, len, b.roof, r.chance(0.5)));
            }
        }
        let bad: Vec<String> = parallel(&jobs, |&(from, along, len, roof, slide)| {
            let tune = Tuning::default();
            let yaw = yaw_of(along);
            let mut p = PlayerSim::new(from, yaw);
            p.vel = along * 10.7;
            let mut i = MoveInput { yaw, wish: Vec2::Y, ..Default::default() };
            for _ in 0..20 {
                p.step(&i, w, &c.features, &tune, SIM_DT);
            }
            i.down = slide;
            let mut last = p.speed();
            while (p.pos - from).dot(along) < len - 1.5 {
                p.step(&i, w, &c.features, &tune, SIM_DT);
                let v = p.speed();
                let off = (p.pos - from).cross(along).y.abs();
                if !p.grounded || (p.pos.y - roof - SKIN).abs() > 0.012 || p.vel.y.abs() > 0.01 || last - v > 0.2 || off > 0.02 || v < 3.0 {
                    return Some(format!("bumped at {} along {along} (slide {slide}): {:?}, {last:.2} then {v:.2} m/s, {:.3} m above the roof, {} up", p.pos, p.state, p.pos.y - roof, p.vel.y));
                }
                last = v;
                if slide && p.state != MoveState::Slide {
                    // Legs only slide so far.
                    break;
                }
            }
            None
        })
        .into_iter()
        .flatten()
        .collect();
        assert!(bad.is_empty(), "{} of 100: {:#?}", bad.len(), &bad[..bad.len().min(6)]);
    }

    /// Onto a bridge from the roof and off it on the other side, on foot and sliding: its ends
    /// stand a finger's breadth proud of the roof, and nobody is to feel that.
    #[test]
    fn the_ends_of_bridges_trip_nobody() {
        let (c, w) = city();
        let bridges: Vec<_> = c.links.iter().filter(|l| l.kind == shared::city::LinkKind::Bridge).step_by(7).collect();
        assert!(bridges.len() > 200);
        for slide in [false, true] {
            let bad: Vec<String> = parallel(&bridges, |l| {
                let (a, b) = (l.path[0].pos, l.path[1].pos);
                let along = flat(b - a).normalize();
                let tune = Tuning::default();
                let yaw = yaw_of(along);
                let mut p = PlayerSim::new(a + Vec3::Y * 0.05, yaw);
                p.vel = along * 12.0;
                let mut i = MoveInput { yaw, wish: Vec2::Y, down: slide, ..Default::default() };
                p.step(&i, w, &c.features, &tune, SIM_DT);
                let mut last = p.speed();
                for k in 0..200 {
                    // Kept sliding for as long as it takes: this is about the floor.
                    i.down = slide && k > 2;
                    p.step(&i, w, &c.features, &tune, SIM_DT);
                    let v = p.speed();
                    let steep = (p.vel.y / v.max(1.0)).abs();
                    if k > 6 && p.grounded && (last - v > 0.35 && (p.state == MoveState::Slide) == slide && v < 40.0 || steep > 0.24) && !(slide && p.state == MoveState::Run) || p.vel.y > 4.5 {
                        return Some(format!("tripped at {} from {a} to {b}: {last:.1} then {v:.1} m/s, {:.1} up, {:?}", p.pos, p.vel.y, p.state));
                    }
                    last = v;
                    if (p.pos - b).dot(along) > -0.5 {
                        break;
                    }
                }
                None
            })
            .into_iter()
            .flatten()
            .collect();
            assert!(bad.is_empty(), "slide {slide}, {} of {}: {:#?}", bad.len(), bridges.len(), &bad[..bad.len().min(6)]);
        }
    }

    #[test]
    fn without_clutter_everything_that_matters_is_still_there() {
        let (c, full) = city();
        let bare = c.world();
        bare.clear_clutter(true);
        assert!(bare.clutter_cleared() && !full.clutter_cleared());
        let gone = c.solids.iter().filter(|s| s.clutter() && s.collides()).count();
        let kept = |s: &&Solid| !s.clutter() && s.collides();
        println!("{gone} solid things go, {} stay", c.solids.iter().filter(kept).count());
        assert!(gone > 8_000);
        // Neither houses nor ways through, pads, mats, tunnels with their doors or pyramids.
        assert!(c.solids.iter().all(|s| !s.clutter() || !matches!(s.role, Role::Building | Role::Route | Role::Ground)));
        for p in &c.features.pads {
            assert!(bare.cast_ray(p.pos + Vec3::Y * 0.2, Vec3::NEG_Y, 0.5).is_some(), "the pad at {} hangs over nothing", p.pos);
        }
        for m in &c.features.mats {
            assert!(bare.cast_ray(m.pos + Vec3::Y * 0.2, Vec3::NEG_Y, 0.5).is_some(), "the mat at {} has gone", m.pos);
        }
        for s in &c.stashes {
            assert!(bare.cast_ray(s.pos + Vec3::Y * 0.3, Vec3::NEG_Y, 0.5).is_some(), "the bag at {} lay on something that has gone", s.pos);
        }
        // Where the machines and planters were there is air.
        let some = c.solids.iter().filter(|s| s.clutter() && s.role == Role::Prop && s.half.y > 0.3 && s.half.min_element() > 0.2);
        let mut felt = 0;
        for s in some.step_by(37) {
            // Under the middle of its top, if nothing else stands on it.
            let from = s.center + Vec3::Y * (s.half.y + 0.5);
            let on = full.cast_ray(from, Vec3::NEG_Y, 0.6).is_some_and(|h| h.dist > 0.0);
            felt += (on && bare.cast_ray(from, Vec3::NEG_Y, 0.6).is_none()) as usize;
        }
        assert!(felt > 100);
        // And back again, as often as one likes.
        for k in 0..5 {
            bare.clear_clutter(k % 2 == 0);
        }
        bare.clear_clutter(true);
    }

    /// Every crossing, with and without the clutter on the roofs.
    #[test]
    fn every_crossing_works_without_clutter_too() {
        let (c, _) = city();
        let w = c.world();
        w.clear_clutter(true);
        assert!(c.links.len() >= 7_800, "expected >= 7800 links after removing world springboards, got {}", c.links.len());
        let bad: Vec<String> = parallel(&(0..c.links.len()).collect::<Vec<_>>(), |&i| {
            let l = &c.links[i];
            let start = l.path[0].pos;
            let mut p = PlayerSim::new(start + Vec3::Y * 0.05, yaw_of(l.path[1].pos - start));
            let mut bot = Bot::new(l.path.clone(), start);
            for _ in 0..12 {
                p.step(&MoveInput { yaw: p.yaw, ..Default::default() }, &w, &c.features, &Tuning::default(), SIM_DT);
            }
            let mut t = 0.0;
            while !bot.done() && t < 40.0 {
                let input = bot.think(&p, &w, SIM_DT);
                p.step(&input, &w, &c.features, &Tuning::default(), SIM_DT);
                if p.events.contains(&MoveEvent::Died) {
                    return Some(format!("{:?} {}->{}: died at {}", l.kind, l.from, l.to, p.pos));
                }
                p.events.clear();
                t += SIM_DT;
            }
            (!bot.done()).then(|| format!("{:?} {}->{}: stuck at {}", l.kind, l.from, l.to, p.pos))
        })
        .into_iter()
        .flatten()
        .collect();
        assert!(bad.is_empty(), "{} crossings: {:#?}", bad.len(), &bad[..bad.len().min(8)]);
    }
}
