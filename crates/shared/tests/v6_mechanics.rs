//! The sixth round of rules: rail bounces and wall jumps without end, arms that tire on a
//! wall, getting well by ducking, a dive at any speed, and edges of roofs that take a hand
//! at dash speed.

mod common;
use common::*;
use shared::glam::{Vec2, Vec3};
use shared::loadout::*;
use shared::movement::*;
use shared::world::Solid;
use shared::{CollisionWorld, SIM_DT};
use std::f32::consts::{FRAC_PI_2, PI};

fn flat(v: Vec3) -> f32 {
    v.x.hypot(v.z)
}

fn count(l: &Lab, t: Trick) -> usize {
    l.tricks().into_iter().filter(|k| *k == t).count()
}

// --- rail bounce and wall jump, on and on --------------------------------------------------

/// In the air beside a face as high as the sky, which looks toward +x, with the rail on.
fn by_the_face(y: f32, vel: Vec3) -> Lab {
    let mut l = Lab::new(&[slab([-30.0, 0.0, -900.0], [0.0, 900.0, 900.0])], Vec3::new(5.0, 300.0, 0.0));
    l.p = PlayerSim::new(Vec3::new(0.45, y, 0.0), -FRAC_PI_2);
    l.p.loadout = Loadout { left: LeftGear::MagRail, ..Default::default() };
    l.p.vel = vel;
    l.log.clear();
    l
}

/// Down, the rail, then Charge and Up `gap` seconds later. What the wall jump added.
fn bounce_and_jump(l: &mut Lab, gap: f32, hold_down: bool) -> Vec3 {
    l.input.down = true;
    l.run(0.05);
    l.input.left = true;
    l.tick();
    l.input.left = false;
    l.input.down = hold_down;
    l.run(gap);
    l.input.charge = true;
    l.input.jump = true;
    let before = l.p.vel;
    l.tick();
    (l.input.charge, l.input.jump, l.input.down) = (false, false, false);
    l.p.vel - before
}

#[test]
fn five_bounces_and_wall_jumps_in_a_row_climb_a_facade() {
    // Back to the wall, looking up, hands off the keys: nothing but the two of them.
    for (gap, hold) in [(0.05, false), (0.12, false), (0.12, true), (0.25, false), (0.35, false)] {
        let mut l = by_the_face(300.0, Vec3::new(0.0, -6.0, 0.0));
        l.input = MoveInput { yaw: -FRAC_PI_2, pitch: 0.9, ..Default::default() };
        let start = l.p.pos.y;
        for k in 1..=5 {
            let added = bounce_and_jump(&mut l, gap, hold);
            let bounces = count(&l, Trick::MagBounce) + count(&l, Trick::MagJump) + count(&l, Trick::MagBoost);
            assert_eq!((count(&l, Trick::Slj), bounces), (k, k), "gap {gap}: {:?} at {}", l.tricks(), l.p.pos);
            assert!(added.y > 1.0, "gap {gap}, jump {k} has to lift: {added}");
            assert!(!l.p.grounded && l.p.pos.x < 1.8, "still by the wall: {}", l.p.pos);
            // As long as the rail takes to load, and no longer.
            l.run(1.5 - gap - 0.05);
        }
        println!("gap {gap}: {:.1} m up after five", l.p.pos.y - start);
        assert!(l.p.pos.y > start + 5.0, "it climbs: {}", l.p.pos.y - start);
        assert!(!l.log.iter().any(|e| matches!(e, MoveEvent::Land { .. })));
    }
}

#[test]
fn bounces_and_wall_jumps_go_along_a_facade_too() {
    // Looking along the wall, on either side of it, and at angles in between, with keys.
    for side in [1.0f32, -1.0] {
        for off in [0.05f32, 0.3, 0.7, 1.1] {
            let mut l = by_the_face(500.0, Vec3::new(0.0, -4.0, -9.0 * side));
            let yaw = if side > 0.0 { -off } else { PI + off };
            l.input = MoveInput { yaw, pitch: 0.7, wish: Vec2::Y, ..Default::default() };
            for k in 1..=5 {
                let before = flat(l.p.vel);
                bounce_and_jump(&mut l, 0.1, false);
                assert_eq!(count(&l, Trick::Slj), k, "side {side}, {off} off the wall: {:?} {:?} at {}", l.p.state, l.tricks(), l.p.pos);
                assert!(flat(l.p.vel) >= before.min(12.0) - 0.1 && l.p.vel.y > 4.0, "{before} then {}", l.p.vel);
                assert_eq!(count(&l, Trick::MagDash), 0, "with Charge ready Up is the wall jump");
                // Steer back to the wall, as anybody would, while the rail loads.
                let mut t = 0.13;
                while t < 1.5 {
                    let gap = l.p.pos.x - 0.35;
                    let lean = (gap * 1.2 - 0.3).clamp(-0.4, 1.0);
                    l.input.yaw = if side > 0.0 { lean } else { PI - lean };
                    l.tick();
                    t += SIM_DT;
                }
                l.input.yaw = yaw;
            }
            assert!(!l.log.iter().any(|e| matches!(e, MoveEvent::Land { .. })), "one airtime");
        }
    }
}

#[test]
fn a_wall_jump_leads_into_a_bounce_as_well() {
    let mut l = by_the_face(300.0, Vec3::new(0.0, 0.0, 0.0));
    l.input = MoveInput { yaw: -FRAC_PI_2, pitch: 0.9, ..Default::default() };
    for k in 1..=5 {
        l.input.charge = true;
        l.tap_jump();
        l.input.charge = false;
        assert_eq!(count(&l, Trick::Slj), k, "{:?}", l.tricks());
        l.run(0.15);
        l.input.down = true;
        l.run(0.03);
        l.input.left = true;
        l.tick();
        (l.input.left, l.input.down) = (false, false);
        assert_eq!(count(&l, Trick::MagJump), k, "{:?}", l.tricks());
        // The keys bring it back to the wall while Charge loads.
        l.input.wish = Vec2::NEG_Y;
        l.run(1.4);
        l.input.wish = Vec2::ZERO;
        l.run(0.1);
    }
}

#[test]
fn only_the_waits_hold_the_chain_up() {
    // Asked for again before Charge or the rail are back, neither comes.
    let mut l = by_the_face(300.0, Vec3::ZERO);
    l.input = MoveInput { yaw: -FRAC_PI_2, pitch: 0.9, ..Default::default() };
    bounce_and_jump(&mut l, 0.1, false);
    l.run(0.8);
    bounce_and_jump(&mut l, 0.1, false);
    assert_eq!(count(&l, Trick::Slj), 1, "{:?}", l.tricks());
    // And without Charge, Up after a bounce is the dash it always was.
    let mut l = by_the_face(300.0, Vec3::new(0.0, -2.0, -11.0));
    l.input = MoveInput { yaw: -0.25, wish: Vec2::Y, left: true, ..Default::default() };
    l.tick();
    l.input.left = false;
    l.run(0.1);
    l.tap_jump();
    assert!(l.did(Trick::MagDash) && !l.did(Trick::Slj), "{:?}", l.tricks());
}

// --- arms on a wall ------------------------------------------------------------------------

/// Down over the edge of a very high roof with this on the arm.
fn over_the_edge(left: LeftGear) -> Lab {
    let mut l = Lab::new(&[slab([-14.0, -200.0, -80.0], [0.0, 40.0, 80.0])], Vec3::new(-0.6, 40.05, 0.0));
    l.p.loadout.left = left;
    l.input.down = true;
    l.until(1.0, |p| p.state == MoveState::Dropdown && p.pos.y < 39.05);
    l
}

#[test]
fn arms_hold_on_to_a_wall_for_two_seconds_and_with_gear_for_three() {
    let hang = |left: LeftGear| {
        let mut l = over_the_edge(left);
        let from = l.p.pos.y;
        let mut was = l.p.drop_left();
        let t = l.until(6.0, |p| p.state != MoveState::Dropdown);
        assert!(l.p.drop_left() < 0.02, "{left:?} let go with {} left", l.p.drop_left());
        was -= l.p.drop_left();
        assert!(was > 0.9);
        (t, from - l.p.pos.y, l)
    };
    let (bare, deep, mut l) = hang(LeftGear::None);
    println!("held on for {bare:.2} s and {deep:.1} m");
    assert!((bare - 2.2).abs() < 0.12, "{bare}");
    // Spent: off the wall into a plain fall, though Down is still held.
    assert_eq!(l.p.state, MoveState::Air);
    let (x, vy) = (l.p.pos.x, l.p.vel.y);
    l.run(0.4);
    assert!(l.p.state == MoveState::Air && l.p.pos.x > x + 0.1 && l.p.vel.y < vy - 7.0, "{:?} {} {}", l.p.state, l.p.pos, l.p.vel);
    for left in [LeftGear::MagRail, LeftGear::Clamp] {
        let (t, ..) = hang(left);
        println!("{left:?}: {t:.2} s");
        assert!((t / bare - 1.5).abs() < 0.06, "{left:?} {t}");
    }
}

#[test]
fn arms_rest_smoothly_once_off_the_wall() {
    let mut l = over_the_edge(LeftGear::None);
    l.run(1.1);
    let left = l.p.drop_left();
    assert!((0.35..0.6).contains(&left), "{left}");
    // Let go of: the wall is left at once, for the moment that it goes on by itself is over.
    l.input.down = false;
    l.run(0.05);
    assert_eq!(l.p.state, MoveState::Air);
    l.run(0.3);
    let mut was = l.p.drop_left();
    for _ in 0..200 {
        l.tick();
        let now = l.p.drop_left();
        assert!((0.0..0.01).contains(&(now - was).max(0.0)) && now >= was - 0.001, "{was} {now}");
        was = now;
    }
    assert_eq!(l.p.drop_left(), 1.0);
}

#[test]
fn tired_arms_still_go_over_an_edge_but_hold_nothing() {
    let shelf = [slab([-14.0, -200.0, -80.0], [0.0, 40.0, 80.0]), slab([0.0, -200.0, -80.0], [30.0, 26.0, 80.0]), slab([30.0, -200.0, -80.0], [60.0, 0.0, 80.0])];
    let mut l = Lab::new(&shelf, Vec3::new(-0.6, 40.05, 0.0));
    l.input.down = true;
    l.until(5.0, |p| p.grounded && p.pos.y < 30.0);
    let tired = l.p.drop_left();
    assert!(tired < 0.25, "{tired}");
    l.input.down = false;
    l.tick();
    l.p.teleport(Vec3::new(29.4, 26.05, 0.0), 0.0);
    assert_eq!(l.p.drop_left(), 1.0, "a respawn is a fresh start");
}

#[test]
fn a_tapped_dropdown_is_the_one_it_always_was() {
    let mut l = over_the_edge(LeftGear::None);
    l.input.down = false;
    let t = l.until(2.0, |p| p.state != MoveState::Dropdown);
    assert!((0.45..0.6).contains(&t), "{t}");
    assert!(l.p.drop_left() > 0.7);
}

// --- getting well -----------------------------------------------------------------------------

/// Seconds until health begins to come back after a blow, and how much a second it then is.
fn recovery(crouch: bool) -> (f32, f32) {
    let mut l = Lab::new(&[runway(300.0)], Vec3::new(0.0, 0.05, 0.0));
    l.run(0.3);
    l.p.strike(80.0);
    l.input.crouch = crouch;
    let wait = l.until(6.0, |p| p.health > 20.01);
    let from = l.p.health;
    assert_eq!(l.p.mending(&l.tune), Some(crouch));
    l.run(1.0);
    (wait, l.p.health - from)
}

#[test]
fn ducking_down_heals_sooner_and_nearly_three_times_as_fast() {
    let ((late, slow), (soon, fast)) = (recovery(false), recovery(true));
    println!("standing after {late:.2} s at {slow:.1}/s, ducked after {soon:.2} s at {fast:.1}/s");
    assert!((late - 3.0).abs() < 0.03 && (soon - 0.75).abs() < 0.03);
    assert!((2.5..=3.0).contains(&(fast / slow)), "{}", fast / slow);
    // And quick legs with it: four seconds after a blow that takes eighty.
    let mut l = Lab::new(&[runway(300.0)], Vec3::new(0.0, 0.05, 0.0));
    l.p.strike(80.0);
    l.input.crouch = true;
    l.run(4.1);
    assert!(l.p.health == 100.0 && l.p.vigor() > 0.97 && l.p.mending(&l.tune).is_none());
}

#[test]
fn only_ducking_on_the_ground_counts() {
    // Up again before it is over, the usual pace goes on; in the air the key is for diving.
    let mut l = Lab::new(&[runway(300.0)], Vec3::new(0.0, 0.05, 0.0));
    l.p.strike(80.0);
    l.input.crouch = true;
    l.run(1.5);
    let had = l.p.health;
    l.input.crouch = false;
    l.run(0.5);
    assert_eq!(l.p.health, had, "standing it takes three seconds");
    let mut l = midair(&[], Vec3::Y * 200.0, Vec3::ZERO);
    l.p.strike(50.0);
    l.input.crouch = true;
    l.run(1.5);
    assert_eq!(l.p.health, 50.0);
}

// --- dive --------------------------------------------------------------------------------------

fn high_up(vel: Vec3) -> Lab {
    let mut l = midair(&[], Vec3::Y * 500.0, vel);
    l.input.wish = Vec2::Y;
    l
}

#[test]
fn crouch_dives_at_any_speed_and_keeps_the_pace() {
    let mut depth = vec![];
    for speed in [0.0f32, 5.0, 10.7, 18.0, 27.0, 40.0] {
        for vy in [6.0f32, 0.0, -12.0] {
            let run = |crouch: bool| {
                let mut l = high_up(Vec3::new(0.0, vy, -speed));
                l.input.wish = if speed > 0.0 { Vec2::Y } else { Vec2::ZERO };
                l.run(0.05);
                l.input.crouch = crouch;
                let v = flat(l.p.vel);
                l.tick();
                assert_eq!(l.p.state == MoveState::Dive, crouch, "{speed} {vy}: at once, or not at all");
                l.run(0.6);
                (l.p.vel, l.p.pos.y, v)
            };
            let ((dive, low, v), (fall, high, _)) = (run(true), run(false));
            assert!(flat(dive) >= v - 0.05, "{speed}: {v} became {}", flat(dive));
            assert!(dive.y < fall.y - 3.0 && low < high - 1.0, "{speed} {vy}: {} against {}", dive.y, fall.y);
            if vy == 0.0 {
                depth.push(high - low);
            }
        }
    }
    println!("deeper than a fall after 0.6 s: {depth:.1?} m");
    assert!(depth.windows(2).all(|w| w[1] < w[0] - 0.05), "the slower, the steeper: {depth:?}");
    assert!(depth[0] > depth[4] * 2.0);
}

#[test]
fn charge_first_and_crouch_is_a_downshift() {
    for mode in DownshiftMode::ALL {
        let mut l = high_up(Vec3::new(0.0, 2.0, -12.0));
        l.p.downshift_mode = mode;
        l.input.charge = true;
        l.run(0.1);
        l.input.crouch = true;
        l.tick();
        assert!(l.p.state == MoveState::Downshift && l.did(Trick::Downshift), "{mode:?} {:?}", l.p.state);
        l.run(0.3);
        assert_eq!(l.p.state, MoveState::Downshift, "and stays one");
        // The window gone, the same keys are a dive.
        let mut l = high_up(Vec3::new(0.0, 2.0, -12.0));
        l.p.downshift_mode = mode;
        l.input.charge = true;
        l.run(0.6);
        l.input.crouch = true;
        l.tick();
        assert!(l.p.state == MoveState::Dive && !l.did(Trick::Downshift));
    }
}

#[test]
fn letting_go_ends_a_dive_at_once() {
    let mut l = high_up(Vec3::new(0.0, 0.0, -14.0));
    l.input.crouch = true;
    l.run(0.4);
    let v = l.p.vel;
    l.input.crouch = false;
    l.tick();
    assert!(l.p.state == MoveState::Air && (l.p.vel - v).length() < 0.5, "{:?} {v} {}", l.p.state, l.p.vel);
    // And it can be steered, all the way round.
    let mut l = high_up(Vec3::new(0.0, 0.0, -14.0));
    l.input.crouch = true;
    l.input.yaw = FRAC_PI_2;
    l.run(0.7);
    assert!(l.p.state == MoveState::Dive && l.p.vel.x < -13.0, "{}", l.p.vel);
    assert!((flat(l.p.vel) - 14.0).abs() < 0.1);
}

#[test]
fn a_dive_from_a_tower_grows_into_a_skydive() {
    let mut l = high_up(Vec3::ZERO);
    l.input.wish = Vec2::ZERO;
    l.input.crouch = true;
    let t = l.until(3.0, |p| p.vel.y < -32.0);
    let mut l2 = high_up(Vec3::ZERO);
    l2.input.wish = Vec2::ZERO;
    let plain = l2.until(3.0, |p| p.vel.y < -32.0);
    println!("32 m/s after {t:.2} s, falling after {plain:.2} s");
    assert!(t < plain * 0.55);
    l.run(2.0);
    assert!((l.p.vel.y + l.tune.skydive_dive).abs() < 0.5, "as fast as head first gets: {}", l.p.vel.y);
    // Steered from a standstill, as when lying on the air.
    l.input.wish = Vec2::Y;
    l.run(1.0);
    assert!(flat(l.p.vel) > 14.0, "{}", l.p.vel);
    l.input.crouch = false;
    l.tick();
    assert_eq!(l.p.state, MoveState::Skydive, "straight over into it");
}

#[test]
fn a_dive_is_judged_by_the_height_it_came_from() {
    let land = |h: f32, crouch: bool, roll: bool| {
        let mut l = Lab::new(&[runway(300.0)], Vec3::new(0.0, 0.05, 0.0));
        l.p = PlayerSim::new(Vec3::Y * h, 0.0);
        l.input.crouch = crouch;
        l.until(6.0, |p| p.pos.y < 3.0);
        if roll {
            l.input.crouch = false;
            // Late enough for the pace it has.
            l.until(1.0, |p| p.pos.y < -p.vel.y * 0.06);
            l.input.down = true;
        }
        l.until(2.0, |p| p.grounded || p.state == MoveState::Dead);
        l.run(0.2);
        (l.p.health, l.did(Trick::Roll))
    };
    for h in [6.0, 11.0, 12.5] {
        assert_eq!(land(h, true, false).0, 100.0, "{h} m is free, dived or not");
    }
    for h in [16.0, 22.0, 28.0] {
        let (dived, fell) = (land(h, true, false).0, land(h, false, false).0);
        assert!((dived - fell).abs() < 6.0 && fell < 99.0, "{h} m: {dived} dived, {fell} fallen");
        assert_eq!(land(h, true, true), (100.0, true), "{h} m: out of a dive into a crisp roll");
    }
    assert_eq!(land(36.0, true, false).0, 0.0, "and no way round what kills");
}

#[test]
fn a_dive_goes_over_into_a_wallrun() {
    let wall = slab([1.2, -200.0, -400.0], [6.0, 200.0, 40.0]);
    for held in [false, true] {
        let mut l = midair(&[wall], Vec3::new(0.0, 40.0, 0.0), Vec3::new(0.0, 0.0, -14.0));
        l.input = MoveInput { wish: Vec2::Y, crouch: true, ..Default::default() };
        l.run(0.5);
        assert!(l.p.vel.y < -17.0, "faster than hands take a wall by themselves: {}", l.p.vel.y);
        l.input.crouch = held;
        l.input.yaw = -0.35;
        l.run(0.05);
        l.input.jump = true;
        l.until(0.5, |p| p.state == MoveState::WallrunR);
        l.input.yaw = 0.0;
        l.input.jump = false;
        l.run(0.3);
        assert!(l.p.state == MoveState::WallrunR && l.p.vel.y > -3.0, "crouch held {held}: {:?}", l.p.state);
    }
}

#[test]
fn a_dive_makes_no_speed_for_anything_else() {
    // What turns falling into speed gets the fall there would have been.
    let sprung = |crouch: bool| {
        let rail = slab([-20.0, 0.0, -30.4], [20.0, 1.0, -30.0]);
        let mut l = Lab::new(&[runway(300.0), rail], Vec3::new(0.0, 0.05, 0.0));
        l.p.loadout.glove = Glove::VaultHook;
        let drop = 14.0;
        l.p.teleport(Vec3::new(0.0, drop, 0.0), 0.0);
        l.p.loadout.glove = Glove::VaultHook;
        l.input = MoveInput { wish: Vec2::Y, crouch, ..Default::default() };
        l.until(3.0, |p| p.pos.y < 0.9 + -p.vel.y * SIM_DT);
        // Put beside the rail at the height a hand would meet it.
        l.p.pos.z = -29.3;
        l.p.vel.z = -8.0;
        l.input.crouch = false;
        l.tap_jump();
        l.run(0.1);
        assert!(l.did(Trick::SpringVault), "{:?} {:?}", l.tricks(), l.p.pos);
        flat(l.p.vel)
    };
    let (dived, fell) = (sprung(true), sprung(false));
    assert!(dived < fell + 0.6, "{dived} out of a dive, {fell} out of a fall");
    // Nor does a glider take a dive for height it never had.
    let glide = |crouch: bool| {
        let mut l = high_up(Vec3::new(0.0, 0.0, -10.0));
        l.p.loadout.back = BackGear::Wingsuit;
        l.input.crouch = crouch;
        l.until(3.0, |p| p.pos.y < 680.0);
        l.input.crouch = false;
        l.input.back = true;
        l.tick();
        assert_eq!(l.p.state, MoveState::Wingsuit);
        -l.p.vel.y
    };
    assert!(glide(true) < glide(false) + 0.6, "{} {}", glide(true), glide(false));
}

#[test]
fn jets_and_leaps_with_crouch_held_are_not_dives() {
    // Crouch and Up together fire the thrusters, and the way up from that is not dived away.
    let mut l = high_up(Vec3::new(0.0, -3.0, -12.0));
    l.p.loadout.leg = LegGear::Thrusters;
    l.run(0.1);
    l.input.crouch = true;
    l.tick();
    l.input.jump = true;
    l.tick();
    let up = l.p.vel.y;
    assert!(up > 4.0, "{up}");
    l.run(0.2);
    assert!(l.p.vel.y > up - 5.0 && l.p.state != MoveState::Dive, "{} {:?}", l.p.vel, l.p.state);
    // Held from the ground into a jump it waits until that is over.
    let mut l = Lab::full_speed(&[runway(300.0)]);
    l.tap_jump();
    l.p.vel.y = 7.0;
    l.run(0.1);
    assert_eq!(l.p.state, MoveState::Air);
}

// --- edges of roofs -----------------------------------------------------------------------------

/// A tall house from x = 0 westwards, its roof at 40, with a coping or a kerb round it.
fn house(rim: usize) -> Vec<Solid> {
    let mut v = vec![slab([-40.0, 0.0, -400.0], [0.0, 40.0, 400.0]), slab([0.0, -2.0, -400.0], [60.0, 0.0, 400.0])];
    // In lengths as the city has them: contacts with one endless sliver are not exact.
    for k in -2..=2 {
        let (a, b) = (k as f32 * 40.0 - 20.0, k as f32 * 40.0 + 20.0);
        match rim {
            1 => v.push(slab([-0.3, 40.0, a], [0.08, 40.3, b])),
            2 => v.push(slab([-0.45, 40.0, a], [0.0, 40.12, b])),
            _ => {}
        }
    }
    v
}

const RIMS: [f32; 3] = [40.0, 40.3, 40.12];

/// Straight or slanting at the edge of a roof at dash speed, with Up some time before the
/// wall or, below zero, after it. What went wrong, if anything did.
fn over_the_lip(rim: usize, speed: f32, angle: f32, feet: f32, early: f32) -> Result<(), String> {
    let dir = Vec3::new(-angle.cos(), 0.0, angle.sin());
    // At that height, still a little on the way up, when it gets there.
    let (t, vy) = (0.25f32, 5.6f32);
    let y = RIMS[rim] + feet - (vy * t - 0.5 * 20.0 * t * t);
    let from = Vec3::new(0.36 + if rim == 1 { 0.08 } else { 0.0 }, y, 0.0) - dir * speed * t;
    let mut l = Lab::new(&house(rim), Vec3::new(30.0, 0.05, 0.0));
    l.p = PlayerSim::new(from, yaw_of(dir));
    l.p.vault_mode = VaultMode::Speed;
    l.p.vel = dir * speed + Vec3::Y * vy;
    l.log.clear();
    l.input = MoveInput { wish: Vec2::Y, yaw: yaw_of(dir), ..Default::default() };
    l.run(t - early);
    l.input.jump = true;
    let (mut top, mut gone) = (f32::MIN, 0.0);
    while !l.log.iter().any(|e| matches!(e, MoveEvent::Trick(Trick::LedgeVault | Trick::SpeedVault))) {
        l.tick();
        gone += SIM_DT;
        if gone > 0.4 {
            return Err(format!("no vault, {:?} at {} {:?}", l.p.state, l.p.pos, l.tricks()));
        }
    }
    l.input.jump = false;
    l.input.down = true;
    while l.p.state != MoveState::Slide {
        l.tick();
        gone += SIM_DT;
        if l.p.state != MoveState::Vault {
            top = top.max(l.p.vel.y);
        }
        if gone > 0.75 {
            return Err(format!("no slide, {:?} at {}", l.p.state, l.p.pos));
        }
    }
    if top > 0.5 {
        return Err(format!("thrown up at {top} m/s"));
    }
    if flat(l.p.vel) < speed - 0.3 {
        return Err(format!("only {} m/s left", flat(l.p.vel)));
    }
    l.run(0.1);
    if l.p.pos.y < 39.9 || l.p.pos.x > 0.1 || l.p.state != MoveState::Slide {
        return Err(format!("not sliding on the roof, {:?} at {}", l.p.state, l.p.pos));
    }
    Ok(())
}

#[test]
fn a_dash_goes_flat_over_the_edge_of_a_roof_and_on_in_a_slide() {
    let (mut tried, mut bad) = (0, vec![]);
    for (rim, lip) in RIMS.into_iter().enumerate() {
        for speed in [18.0f32, 22.0, 25.0, 28.0, 35.0] {
            // From straight at it to nearly along it, both ways.
            for angle in [0.0f32, 0.35, 0.7, 1.05, -0.35, -0.7, -1.05] {
                for feet in [-0.9f32, -0.6, -0.3, 0.0, 0.2, 0.35] {
                    for early in [0.17f32, 0.10, 0.05, 0.0, -0.05, -0.12] {
                        if early <= 0.0 && feet > -0.46 + lip - 40.0 {
                            // By then it has been stepped onto or flown over.
                            continue;
                        }
                        tried += 1;
                        if let Err(e) = over_the_lip(rim, speed, angle, feet, early) {
                            bad.push(format!("rim {rim}, {speed} m/s, {angle} rad, feet {feet:+}, {early} s early: {e}"));
                        }
                    }
                }
            }
        }
    }
    println!("{} of {tried} ways over the edge of a roof go flat into a slide", tried - bad.len());
    assert!(tried > 2500 && bad.is_empty(), "{} of {tried}:\n{}", bad.len(), bad[..bad.len().min(40)].join("\n"));
}

#[test]
fn in_monkey_mode_the_same_edge_gives_height() {
    for (rim, lip) in RIMS.into_iter().enumerate() {
        for feet in [-0.9f32, -0.5, 0.0] {
            for hold in [false, true] {
                let mut l = Lab::new(&house(rim), Vec3::new(30.0, 0.05, 0.0));
                l.p = PlayerSim::new(Vec3::new(3.0, lip + feet, 0.0), FRAC_PI_2);
                l.p.vel = Vec3::new(-20.0, 1.0, 0.0);
                l.input = MoveInput { wish: Vec2::Y, yaw: FRAC_PI_2, jump: true, ..Default::default() };
                l.until(0.4, |p| p.state == MoveState::Vault);
                l.input.jump = hold;
                l.until(0.5, |p| p.state != MoveState::Vault);
                l.run(if hold { 0.12 } else { 0.0 });
                assert!(l.p.vel.y > if hold { 6.5 } else { 4.5 } && flat(l.p.vel) > 19.5, "rim {rim} feet {feet} hold {hold}: {}", l.p.vel);
            }
        }
    }
}

/// Over the edge, off the wall, along it, round if `double`, dash, over the edge again and
/// on in a slide. Everything a hand does a little differently each time is a number here.
struct Dash {
    rim: usize,
    double: bool,
    /// How far down the wall before the wall jump, seconds on the wall, how far the view
    /// turns to the roof after the dash, and how long until Up.
    deep: f32,
    on_wall: f32,
    turn: f32,
    then: f32,
}

fn dropdown_dash(d: &Dash) -> Result<(f32, f32), String> {
    let mut l = Lab::new(&house(d.rim), Vec3::new(-0.8, RIMS[d.rim].max(40.0) + 0.05, 0.0));
    l.run(0.2);
    l.p.vault_mode = VaultMode::Speed;
    l.input.down = true;
    l.tick();
    l.input.down = false;
    let wait = |l: &mut Lab, secs: f32, what: &str, f: &dyn Fn(&Lab) -> bool| {
        let start = l.t;
        while !f(l) {
            l.tick();
            if l.t - start > secs {
                return Err(format!("{what}: {:?} at {} vel {} {:?}", l.p.state, l.p.pos, l.p.vel, l.tricks()));
            }
        }
        Ok(())
    };
    wait(&mut l, 1.0, "down the wall", &|l| l.p.state == MoveState::Dropdown && l.p.pos.y < 40.0 - d.deep)?;
    l.input.wish = Vec2::Y;
    l.input.charge = true;
    l.input.jump = true;
    wait(&mut l, 0.15, "wall jump", &|l| l.did(Trick::Slj))?;
    (l.input.charge, l.input.jump) = (false, false);
    l.input.yaw = 0.12;
    l.run(0.05);
    l.input.jump = true;
    wait(&mut l, 0.5, "wallrun", &|l| l.p.state == MoveState::WallrunL)?;
    l.input.jump = false;
    l.input.yaw = 0.0;
    l.run(d.on_wall);
    if d.double {
        l.input.yaw = PI;
        l.input.quickturn = true;
        l.tick();
        l.input.quickturn = false;
        wait(&mut l, 0.1, "other arm", &|l| l.p.state == MoveState::WallrunR)?;
        l.run(d.on_wall);
    }
    l.tap_jump();
    let dash = flat(l.p.vel);
    if !l.did(if d.double { Trick::DoubleWallrunDash } else { Trick::ChargedDash }) {
        return Err(format!("no dash {:?}", l.tricks()));
    }
    l.input.yaw = if d.double { PI - d.turn } else { d.turn };
    l.run(d.then);
    l.input.jump = true;
    wait(&mut l, 0.45, "over the edge", &|l| l.did(Trick::DropdownDash))?;
    let over = flat(l.p.vel);
    l.input.jump = false;
    l.input.down = true;
    wait(&mut l, 0.7, "slide", &|l| l.p.state == MoveState::Slide)?;
    if l.p.pos.y < 39.9 || flat(l.p.vel) < over - 0.2 || over < dash - 0.6 || l.p.health < 100.0 {
        return Err(format!("dash {dash:.1}, over {over:.1}, slide {:.1} at {}", flat(l.p.vel), l.p.pos));
    }
    Ok((dash, flat(l.p.vel)))
}

#[test]
fn dropdown_dashes_work_every_time() {
    for double in [false, true] {
        // Twice as long on the wall it sinks out of reach from further down.
        let depths: &[f32] = if double { &[0.95, 1.05, 1.2, 1.35] } else { &[0.95, 1.05, 1.3, 1.6] };
        let (mut done, mut slowest) = (0, f32::MAX);
        let mut failed = vec![];
        for rim in 0..RIMS.len() {
            for &deep in depths {
                for on_wall in [0.05f32, 0.10, 0.16] {
                    for turn in [0.15f32, 0.35, 0.7, 1.1] {
                        for then in [0.05f32, 0.12, 0.20, 0.28] {
                            let d = Dash { rim, double, deep, on_wall, turn, then };
                            match dropdown_dash(&d) {
                                Ok((_, slide)) => {
                                    done += 1;
                                    slowest = slowest.min(slide);
                                }
                                Err(e) => failed.push(format!("rim {rim}, {deep} m down, {on_wall} s on the wall, turned {turn}, Up {then} s later: {e}")),
                            }
                        }
                    }
                }
            }
        }
        println!("double {double}: {done} worked, {} did not, slide at {slowest:.1} m/s or more", failed.len());
        assert!(failed.is_empty(), "{} of {}:\n{}", failed.len(), failed.len() + done, failed[..failed.len().min(12)].join("\n"));
    }
}

#[test]
fn real_roofs_take_a_hand_at_dash_speed() {
    // The same on houses of the default city, whatever stands on their roofs.
    let c = shared::city::City::generate(shared::DEFAULT_SEED);
    let w = shared::BoxWorld::new(&c.solids);
    let tune = Tuning::default();
    let (mut tried, mut bad) = (0, vec![]);
    for (i, b) in c.buildings.iter().enumerate().step_by(5) {
        for side in 0..4 {
            let n = [Vec3::X, Vec3::Z, Vec3::NEG_X, Vec3::NEG_Z][side];
            let mid = b.center();
            let face = match side {
                0 => Vec3::new(b.max.x, b.roof, mid.y),
                1 => Vec3::new(mid.x, b.roof, b.max.y),
                2 => Vec3::new(b.min.x, b.roof, mid.y),
                _ => Vec3::new(mid.x, b.roof, b.min.y),
            };
            let Some(h) = w.cast_ray(face - n * 0.12 + Vec3::Y * 2.0, Vec3::NEG_Y, 2.5) else { continue };
            let lip = face.y + 2.0 - h.dist;
            for (speed, angle, feet) in [(22.0f32, 0.0f32, -0.6f32), (28.0, 0.4, -0.3), (25.0, -0.6, -0.8), (28.0, 0.0, 0.2)] {
                let dir = -n * angle.cos() + Vec3::new(-n.z, 0.0, n.x) * angle.sin();
                let t = 0.25;
                let start = (face + n * 0.37 - dir * speed * t).with_y(lip + feet - 0.775);
                let clear = |up: f32, len: f32| w.cast_capsule(STAND, start.with_y(lip + up), dir, len).is_none();
                // Somewhere to come from and somewhere to go.
                if h.dist <= 0.0 || w.overlaps(STAND, start) || !clear(feet - 0.7, speed * t - 0.6) || !clear(0.5, speed * t + 5.0) {
                    continue;
                }
                let mut p = PlayerSim::new(start, yaw_of(dir));
                p.vault_mode = VaultMode::Speed;
                p.vel = dir * speed + Vec3::Y * 5.6;
                let mut input = MoveInput { wish: Vec2::Y, yaw: yaw_of(dir), ..Default::default() };
                let (mut over, mut slid, mut cable, mut up) = (false, false, false, f32::MIN);
                for k in 0..(0.9 / SIM_DT) as usize {
                    input.jump = (18..28).contains(&k);
                    input.down = over;
                    p.step(&input, &w, &c.features, &tune, SIM_DT);
                    // A cable took over: nothing to learn from that.
                    cable |= p.state == MoveState::Zipline;
                    over |= p.events.drain(..).any(|e| matches!(e, MoveEvent::Trick(Trick::LedgeVault | Trick::SpeedVault)));
                    if over && p.state != MoveState::Vault && !slid {
                        up = up.max(p.vel.y);
                    }
                    slid |= p.state == MoveState::Slide || c.features.mat_at(p.pos).is_some();
                    if slid {
                        break;
                    }
                }
                if cable {
                    continue;
                }
                tried += 1;
                if !(over && slid && up < 0.5) {
                    bad.push(format!("building {i} side {side} {speed} m/s {angle}: over {over} slid {slid} up {up:.1} at {}", p.pos));
                }
            }
        }
    }
    println!("{} of {tried} roofs taken in full flight", tried - bad.len());
    assert!(tried > 700 && bad.len() * 100 <= tried * 2, "{} of {tried}:\n{}", bad.len(), bad[..bad.len().min(20)].join("\n"));
}
