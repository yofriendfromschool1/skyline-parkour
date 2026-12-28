//! The newer gear: what each piece gives, and exactly how much of it.

mod common;
use common::*;
use shared::SIM_DT;
use shared::glam::{Vec2, Vec3};
use shared::loadout::*;
use shared::movement::*;
use shared::world::*;
use std::f32::consts::{FRAC_PI_2, PI};

fn sky(vel: Vec3) -> Lab {
    midair(&[slab([-60.0, -80.0, -60.0], [60.0, -78.0, 60.0])], Vec3::ZERO, vel)
}

fn tap(l: &mut Lab, key: fn(&mut MoveInput, bool)) {
    key(&mut l.input, true);
    l.tick();
    key(&mut l.input, false);
    l.tick();
}
fn left(i: &mut MoveInput, on: bool) {
    i.left = on;
}
fn back(i: &mut MoveInput, on: bool) {
    i.back = on;
}

// --- pulse gauntlet ----------------------------------------------------------------

#[test]
fn a_pulse_pushes_the_same_every_time_wherever_the_view_points() {
    for (yaw, pitch) in [(0.0, 0.0), (FRAC_PI_2, 0.0), (2.0, 0.7), (-1.0, -0.6), (0.3, 1.4)] {
        let mut l = sky(Vec3::ZERO);
        l.p.loadout.left = LeftGear::Pulse;
        (l.input.yaw, l.input.pitch) = (yaw, pitch);
        l.input.left = true;
        l.tick();
        let dir = look_dir(yaw, pitch);
        assert!(l.did(Trick::Pulse) && l.p.vel.distance(dir * 13.5) < 0.4, "looking {yaw} {pitch}: {}", l.p.vel);
        assert!(l.log.iter().any(|e| matches!(e, MoveEvent::Pulse(d) if d.distance(dir) < 0.01)));
    }
    // On top of what is already going that way, instead of what is not.
    let push = |vel: Vec3| {
        let mut l = sky(vel);
        l.p.loadout.left = LeftGear::Pulse;
        l.input.left = true;
        l.tick();
        l.p.vel
    };
    assert!((push(Vec3::NEG_Z * 10.0).z + 23.5).abs() < 0.1);
    assert!((push(Vec3::Z * 10.0).z + 13.5).abs() < 0.1, "{}", push(Vec3::Z * 10.0));
    assert!((push(Vec3::X * 10.0).x - 10.0).abs() < 0.1, "sideways speed is left alone");
    // From the ground as well.
    let mut l = Lab::new(&[runway(200.0)], Vec3::new(0.0, 0.05, 0.0));
    l.p.loadout.left = LeftGear::Pulse;
    l.input.left = true;
    l.tick();
    assert!(l.p.speed() > 13.0 && !l.p.grounded);
}

#[test]
fn pulses_come_in_twos_and_one_returns_in_midair() {
    let mut l = sky(Vec3::ZERO);
    l.p.loadout.left = LeftGear::Pulse;
    l.input.pitch = 1.5;
    let fired = |l: &Lab| l.tricks().iter().filter(|t| **t == Trick::Pulse).count();
    for _ in 0..4 {
        tap(&mut l, left);
    }
    assert!(fired(&l) == 2 && l.p.pulse_charges(&l.tune).0 == 0 && l.log.contains(&MoveEvent::GearDenied));
    l.run(0.9);
    tap(&mut l, left);
    assert_eq!(fired(&l), 2, "a full second each");
    l.run(0.15);
    tap(&mut l, left);
    assert_eq!(fired(&l), 3);
    l.run(1.5);
    tap(&mut l, left);
    assert!(!l.p.grounded && fired(&l) == 3, "only one comes back before landing");
    let mut l = Lab::new(&[runway(60.0)], Vec3::new(0.0, 0.05, 0.0));
    l.p.loadout.left = LeftGear::Pulse;
    l.input.pitch = 0.3;
    for _ in 0..2 {
        tap(&mut l, left);
    }
    l.until(4.0, |p| p.grounded);
    l.run(2.1);
    assert_eq!(l.p.pulse_charges(&l.tune).0, 2);
}

// --- wingsuit ----------------------------------------------------------------------

fn flying(vel: Vec3) -> Lab {
    let mut l = sky(vel);
    l.p.loadout.back = BackGear::Wingsuit;
    l.input.wish = Vec2::Y;
    tap(&mut l, back);
    assert_eq!(l.p.state, MoveState::Wingsuit, "{:?}", l.log);
    l
}

#[test]
fn a_wingsuit_trades_height_for_speed_and_back() {
    let mut l = flying(Vec3::new(0.0, -2.0, -16.0));
    let y = l.p.pos.y;
    l.input.pitch = -0.8;
    l.run(1.4);
    let (dived, fast) = (y - l.p.pos.y, l.p.vel.length());
    println!("dived {dived:.0} m: 16 -> {fast:.0} m/s");
    assert!(fast > 27.0);
    l.input.pitch = 0.9;
    l.until(2.0, |p| p.vel.y > 0.0);
    let low = l.p.pos.y;
    l.until(4.0, |p| p.vel.y < 0.0);
    let top = l.p.pos.y;
    println!("pulled up: {:.0} m of it back, {:.0} m/s left", top - low, l.p.vel.length());
    assert!(top - low > dived * 0.35 && top < y + 1.0, "never higher than it started");
    // Nose up for good: it stalls and falls, it never hovers.
    let at = l.p.pos.y;
    l.input.pitch = 1.4;
    l.run(3.0);
    assert!(l.p.pos.y < at - 4.0, "hung in the air: {} -> {}", at, l.p.pos.y);
    // Level it covers ground, and turns with the view.
    let mut l = flying(Vec3::new(0.0, -1.0, -20.0));
    let from = l.p.pos;
    l.input.yaw = 0.9;
    l.run(1.5);
    let moved = l.p.pos - from;
    assert!(Vec2::new(moved.x, moved.z).length() > -moved.y * 3.0, "{moved}");
    assert!((yaw_of(l.p.vel) - 0.9).abs() < 0.1);
}

#[test]
fn a_wingsuit_drains_faster_the_faster_it_goes_and_lands_as_hard_as_it_comes_in() {
    let drain = |speed: f32| {
        let mut l = flying(Vec3::new(0.0, -2.0, -speed));
        let before = l.p.back_charge(&l.tune);
        l.run(0.5);
        before - l.p.back_charge(&l.tune)
    };
    assert!(drain(42.0) > drain(20.0) * 1.6, "{} {}", drain(42.0), drain(20.0));
    // Straight at the ground far faster than legs could take, and pulled up in time.
    let floor = slab([-60.0, -42.0, -250.0], [60.0, -40.0, 10.0]);
    for (pitch, unhurt) in [(-0.9, false), (0.25, true)] {
        let mut l = midair(&[floor], Vec3::ZERO, Vec3::new(0.0, -34.0, -20.0));
        l.p.loadout.back = BackGear::Wingsuit;
        tap(&mut l, back);
        l.input.pitch = pitch;
        l.until(12.0, |p| p.grounded || p.vel.y > -4.0);
        l.input.pitch = -0.15;
        l.until(12.0, |p| p.grounded);
        l.run(0.3);
        assert!((l.p.health == 100.0) == unhurt && (!unhurt || l.p.speed() > 9.0), "{pitch}: {} {}", l.p.health, l.p.speed());
    }
}

#[test]
fn wing_vaults_refill_it_and_dashes_throw_it() {
    // Skimming a wall top.
    let mut l = flying(Vec3::new(0.0, 0.0, -20.0));
    l.run(1.0);
    let before = l.p.back_charge(&l.tune);
    let at = l.p.pos;
    let block = Solid::from_min_max(at + Vec3::new(-5.0, -30.0, -9.0), at + Vec3::new(5.0, l.p.vel.y * 0.3 + 0.6, -6.0), Surface::Concrete, Role::Building);
    l.world = shared::BoxWorld::new(&[block]);
    l.vaults = true;
    l.until(1.0, |p| p.state == MoveState::Vault);
    assert!(before < 0.95 && l.did(Trick::WingVault));
    // It flows back in over the next moments, for the eye to see.
    let mut last = l.p.back_charge(&l.tune);
    for _ in 0..12 {
        l.tick();
        assert!(l.p.back_charge(&l.tune) >= last);
        last = l.p.back_charge(&l.tune);
    }
    assert_eq!(last, 1.0);
    // Out of a dash the suit adds to it.
    let wall = slab([1.6, -60.0, -90.0], [6.0, 60.0, 90.0]);
    let mut l = midair(&[wall], Vec3::new(0.7, 0.0, 0.0), Vec3::new(0.0, -1.0, -11.0));
    (l.p.loadout.left, l.p.loadout.back) = (LeftGear::MagRail, BackGear::Wingsuit);
    (l.input.wish, l.input.yaw) = (Vec2::Y, 0.25);
    tap(&mut l, left);
    l.run(0.05);
    l.tap_jump();
    let v = l.p.speed();
    l.run(0.2);
    tap(&mut l, back);
    println!("mag dash {v:.1}, wing dash {:.1} m/s", l.p.vel.length());
    assert!(l.did(Trick::MagDash) && l.did(Trick::WingDash) && l.p.vel.length() > v + 4.0);
    // The combo goes on through it.
    assert_eq!(l.p.flow.chain, 3);
}

// --- resetter ----------------------------------------------------------------------

#[test]
fn the_resetter_gives_every_wall_charge_back_once_per_airtime() {
    let wall = slab([1.6, -60.0, -90.0], [6.0, 60.0, 90.0]);
    let mut l = midair(&[wall], Vec3::new(0.8, 0.0, 0.0), Vec3::new(0.0, 3.0, -12.0));
    l.p.loadout.back = BackGear::Resetter;
    let spend = |l: &mut Lab| (l.p.left_wallrun_used, l.p.right_wallrun_used, l.p.wcb_charges) = (true, true, 0);
    let fresh = |l: &Lab| !l.p.left_wallrun_used && !l.p.right_wallrun_used && l.p.wcb_charges == MAX_WCB;
    spend(&mut l);
    assert!(!reach_for(&mut l, 1.0, 0.0, 0.1), "nothing left");
    l.input.jump = false;
    l.run(0.25);
    l.p.vel.y = 2.0;
    tap(&mut l, back);
    assert!(fresh(&l) && l.did(Trick::Reset) && l.log.contains(&MoveEvent::Reset) && !l.p.reset_ready());
    assert!(reach_for(&mut l, 1.0, 0.0, 0.4), "and it can be used at once");
    spend(&mut l);
    tap(&mut l, back);
    assert!(!fresh(&l) && l.log.contains(&MoveEvent::GearDenied), "once is all");
    // Landing brings it back.
    let mut l = Lab::full_speed(&[runway(200.0)]);
    l.p.loadout.back = BackGear::Resetter;
    for _ in 0..2 {
        l.tap_jump();
        l.run(0.1);
        spend(&mut l);
        tap(&mut l, back);
        assert!(fresh(&l));
        l.until(2.0, |p| p.grounded);
    }
}

// --- spring pack -------------------------------------------------------------------

#[test]
fn springs_go_where_they_are_aimed_three_at_most() {
    let mut l = Lab::new(&[runway(200.0)], Vec3::new(0.0, 0.05, 0.0));
    l.p.loadout.back = BackGear::Springs;
    for k in 0..4 {
        (l.input.yaw, l.input.pitch) = (k as f32 * FRAC_PI_2 * 0.5, -0.4);
        tap(&mut l, back);
        l.run(0.3);
    }
    let eye = EYE_STAND;
    assert_eq!(l.p.springs.len(), 3, "the oldest makes way");
    for (s, k) in l.p.springs.iter().zip(1..) {
        let want = look_flat(k as f32 * FRAC_PI_2 * 0.5) * (eye / 0.4f32.tan());
        assert!(Vec3::new(s.x, 0.0, s.z).distance(want) < 0.2 && s.y.abs() < 0.01, "{s} instead of {want}");
    }
    // Looking at the sky it lands at the feet; over nothing there is no pad.
    l.input.pitch = 1.0;
    tap(&mut l, back);
    assert!(l.p.springs.last().unwrap().distance(l.p.pos) < 0.3);
    assert!(l.did(Trick::SpringPad), "and throws whoever dropped it");
    let mut l = sky(Vec3::ZERO);
    l.p.loadout.back = BackGear::Springs;
    tap(&mut l, back);
    assert!(l.p.springs.is_empty() && l.log.contains(&MoveEvent::GearDenied));
    // Taking the pack off takes the pads in.
    let mut l = Lab::new(&[runway(200.0)], Vec3::new(0.0, 0.05, 0.0));
    l.p.loadout.back = BackGear::Springs;
    tap(&mut l, back);
    l.p.loadout.back = BackGear::None;
    l.tick();
    assert!(l.p.springs.is_empty());
}

#[test]
fn a_spring_throws_high_and_catches_any_fall() {
    for (height, mine) in [(2.0, true), (60.0, true), (60.0, false)] {
        let mut l = Lab::new(&[runway(200.0)], Vec3::new(0.0, 0.05, 0.0));
        l.p = PlayerSim::new(Vec3::Y * height, 0.0);
        // Somebody else's works just as well.
        if mine {
            l.p.loadout.back = BackGear::Springs;
            l.p.springs.push(Vec3::ZERO);
        } else {
            l.p.other_springs.push(Vec3::ZERO);
        }
        (l.p.left_wallrun_used, l.p.wcb_charges) = (true, 0);
        l.until(5.0, |p| p.vel.y > 5.0);
        let mut top = 0f32;
        l.until(3.0, |p| {
            top = top.max(p.pos.y);
            p.vel.y < 0.0
        });
        println!("spring under a fall of {height} m: thrown {top:.1} m up");
        assert!(l.did(Trick::SpringPad) && l.p.health == 100.0 && (6.5..8.0).contains(&top));
        assert!(!l.p.left_wallrun_used && l.p.wcb_charges == MAX_WCB);
    }
    // Charged, it throws forward instead.
    let mut l = Lab::full_speed(&[runway(200.0)]);
    l.p.loadout.back = BackGear::Springs;
    let ahead = l.p.pos + Vec3::NEG_Z * 3.0;
    l.p.springs.push(Vec3::new(ahead.x, 0.0, ahead.z));
    l.input.charge = true;
    l.until(1.0, |p| p.vel.y > 5.0);
    assert!(l.did(Trick::SpringboardDash) && l.p.speed() > 18.0, "{:?} {}", l.tricks(), l.p.speed());
}

// --- thrusters ---------------------------------------------------------------------

#[test]
fn thrusters_jump_once_in_midair_with_the_best_speed_so_far() {
    let mut l = sky(Vec3::new(0.0, 2.0, -21.0));
    l.p.loadout.leg = LegGear::Thrusters;
    l.run(0.2);
    // Something slowed it down since.
    l.p.vel = Vec3::new(0.0, -9.0, -6.0);
    l.input.wish = Vec2::Y;
    l.tap_jump();
    assert!(!l.did(Trick::JetJump), "Space alone is not it");
    l.input.crouch = true;
    l.tap_jump();
    println!("thrust jump: {:.1} on, {:.1} up", l.p.speed(), l.p.vel.y);
    assert!(l.did(Trick::JetJump) && l.p.vel.y > 9.0 && l.p.speed() > 20.5);
    l.run(0.3);
    let vy = l.p.vel.y;
    l.tap_jump();
    assert!(l.p.vel.y < vy, "only one before landing");
    // Without the boots, nothing.
    let mut l = sky(Vec3::NEG_Z * 9.0);
    l.run(0.2);
    l.input.crouch = true;
    l.tap_jump();
    assert!(l.p.vel.y < 0.0);
}

// --- phase boots -------------------------------------------------------------------

fn phase(solids: &[Solid], at: Vec3) -> Lab {
    let mut l = Lab::new(solids, at);
    l.p.loadout.leg = LegGear::Phase;
    l
}

#[test]
fn a_blink_goes_to_the_hologram_and_no_further_than_nineteen_metres() {
    let mut l = phase(&[runway(200.0)], Vec3::new(0.0, 0.05, 0.0));
    l.input.pitch = 0.15;
    l.input.leg = true;
    l.run(0.2);
    let aim = l.p.blink_target().expect("a hologram while the key is held");
    assert!(l.p.pos.length() < 0.3 && !l.did(Trick::Blink), "nothing happens until it is let go");
    l.input.leg = false;
    l.tick();
    let far = l.p.pos.distance(Vec3::ZERO);
    println!("blinked {far:.1} m");
    assert!(l.did(Trick::Blink) && l.p.pos.distance(aim) < 0.3 && (18.0..19.6).contains(&far));
    assert!(l.p.blink_target().is_none());
    // It needs a while.
    l.input.leg = true;
    l.tick();
    assert!(l.p.blink_target().is_none() && l.log.contains(&MoveEvent::GearDenied));
    l.run(4.1);
    assert!(l.p.blink_target().is_some());
}

#[test]
fn blinks_never_end_inside_anything() {
    // At a wall, at a floor, up onto a roof, along a low passage, all round.
    let solids = [
        runway(200.0),
        slab([-30.0, 0.0, -14.0], [30.0, 5.0, -10.0]),
        slab([6.0, 1.95, -9.0], [12.0, 3.0, 9.0]),
        slab([-12.0, 0.0, -9.0], [-9.0, 2.4, 9.0]),
    ];
    let mut done = 0;
    for k in 0..160 {
        let mut l = phase(&solids, Vec3::new(0.0, 0.05, 0.0));
        (l.input.yaw, l.input.pitch) = (k as f32 * PI / 20.0, ((k / 40) as f32 - 1.2) * 0.35);
        l.input.leg = true;
        l.tick();
        let aimed = l.p.blink_target().is_some();
        l.input.leg = false;
        l.tick(); // every tick checks that the body is not in a wall
        l.run(0.05);
        assert_eq!(l.did(Trick::Blink), aimed);
        done += aimed as u32;
    }
    println!("{done} of 160 directions had somewhere to go");
    assert!(done > 120);
    // Looking at a roof edge from above lands on the roof.
    let mut l = phase(&solids, Vec3::new(0.0, 0.05, 0.0));
    l.p.pos.y = 9.0;
    l.input.pitch = -0.45;
    l.input.leg = true;
    l.tick();
    l.input.leg = false;
    l.run(0.1);
    assert!(l.p.grounded && (l.p.pos.y - 5.0).abs() < 0.2, "{}", l.p.pos);
}

#[test]
fn a_blink_stops_a_fall_and_keeps_the_pace() {
    let mut l = sky(Vec3::new(0.0, -30.0, -15.0));
    l.p.loadout.leg = LegGear::Phase;
    l.input.leg = true;
    l.tick();
    l.input.leg = false;
    l.tick();
    assert!(l.p.vel.y > -1.0 && (l.p.speed() - 15.0).abs() < 0.3, "{}", l.p.vel);
}

// --- all of it ---------------------------------------------------------------------

#[test]
fn back_and_leg_gear_are_worn_together() {
    // Stim in, thrusters out: neither knows about the other.
    let mut l = sky(Vec3::new(0.0, 1.0, -10.0));
    (l.p.loadout.back, l.p.loadout.leg) = (BackGear::Overdrive, LegGear::Thrusters);
    tap(&mut l, back);
    l.run(0.1);
    l.input.crouch = true;
    l.tap_jump();
    assert!(l.p.overdrive > 0.0 && l.did(Trick::JetJump));
    // None of it is allowed in a trial, one piece at a time.
    for l in [
        Loadout { left: LeftGear::Pulse, ..Default::default() },
        Loadout { back: BackGear::Resetter, ..Default::default() },
        Loadout { leg: LegGear::Phase, ..Default::default() },
    ] {
        assert!(!l.trial_legal());
    }
    assert!(Loadout { glove: Glove::Radiant, ..Default::default() }.trial_legal());
}

#[test]
fn holding_every_key_with_every_gear_never_breaks_anything() {
    // `Lab::tick` fails on any overlap or NaN.
    let mut rng = shared::rng::Rng::new(41);
    let mut solids = vec![runway(60.0), slab([-31.0, 0.0, -61.0], [31.0, 30.0, -60.0]), slab([-31.0, 0.0, 10.0], [31.0, 30.0, 11.0])];
    solids.extend([slab([-31.0, 0.0, -61.0], [-30.0, 30.0, 11.0]), slab([30.0, 0.0, -61.0], [31.0, 30.0, 11.0])]);
    for i in 0..9 {
        let (x, z) = (rng.range(-24.0, 24.0), rng.range(-52.0, -6.0));
        solids.push(slab([x, 0.0, z], [x + 3.0, 0.8 + i as f32, z + 2.5]));
    }
    for left in LeftGear::ALL {
        for back in BackGear::ALL {
            for (k, leg) in LegGear::ALL.iter().enumerate() {
                let mut l = Lab::new(&solids, Vec3::new(0.0, 0.05, 2.0));
                l.p.loadout = Loadout { glove: Glove::Radiant, left: *left, back: *back, leg: *leg, hip: HipGear::ALL[k % 3], ..Default::default() };
                l.features = Features::default().with_anchors(vec![Vec3::new(4.0, 9.0, -20.0), Vec3::new(-9.0, 7.0, -40.0)]);
                for _ in 0..30 {
                    l.input = MoveInput {
                        wish: Vec2::new(rng.range(-1.0, 1.0), rng.range(-0.3, 1.0)),
                        yaw: rng.range(-PI, PI),
                        pitch: rng.range(-1.3, 1.3),
                        jump: rng.chance(0.5),
                        down: rng.chance(0.2),
                        crouch: rng.chance(0.2),
                        charge: rng.chance(0.2),
                        left: rng.chance(0.4),
                        back: rng.chance(0.4),
                        leg: rng.chance(0.4),
                        hip: rng.chance(0.4),
                        ..Default::default()
                    };
                    l.run(rng.range(1.0, 14.0) * SIM_DT);
                }
                let p = l.p.pos;
                // Walls are no obstacle to a phase sword.
                assert!(*back == BackGear::Sword || (p.x.abs() < 31.0 && (-61.0..11.0).contains(&p.z) && p.y > -1.0), "{left:?} {back:?} {leg:?} got out to {p}");
            }
        }
    }
}
