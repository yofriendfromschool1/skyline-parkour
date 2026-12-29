//! Dashes: a bare one is a push, and real speed comes from what is fed into it.

mod common;
use common::*;
use shared::SIM_DT;
use shared::glam::{Vec2, Vec3};
use shared::loadout::LeftGear;
use shared::movement::*;
use shared::world::Solid;
use std::f32::consts::{FRAC_PI_2, PI};

/// A long wall on the right of anyone heading for -Z, its face at x = 1.6.
fn right_wall() -> Solid {
    slab([1.6, -60.0, -90.0], [6.0, 60.0, 90.0])
}

/// On that wall for `held` seconds, having come in at `speed` and falling at `fall`.
fn running(speed: f32, fall: f32, held: f32) -> Lab {
    let mut l = midair(&[right_wall()], Vec3::new(0.8, 0.0, 0.0), Vec3::new(0.0, 3.0 - fall, -speed));
    assert!(reach_for(&mut l, 1.0, 0.0, 0.4), "never got onto the wall: {:?}", l.tricks());
    // The tap that kicks off takes two more ticks.
    l.run(held - 2.0 * SIM_DT);
    l
}

/// Tap Up. Returns the speed along the wall before, and all of it after.
fn dash(l: &mut Lab) -> (f32, f32) {
    let before = l.p.vel.z.abs();
    l.tap_jump();
    (before, l.p.speed())
}

fn heading(l: &Lab) -> Vec3 {
    Vec3::new(l.p.vel.x, 0.0, l.p.vel.z).normalize()
}

/// High-speed dash baseline (>= 13.5 m/s required by V11a Legacy rules).
const JOG: f32 = 14.0;
/// Standard sprint speed for downshift-into-vault/slide tests.
const RUN: f32 = 10.7;

#[test]
fn a_bare_dash_is_a_modest_push() {
    println!("held     14.0 m/s becomes");
    let mut last = f32::MAX;
    for ms in [25.0, 40.0, 64.0, 100.0, 140.0, 180.0, 250.0, 330.0, 420.0] {
        let mut l = running(JOG, 0.0, ms / 1000.0);
        let (_, after) = dash(&mut l);
        println!("{ms:3.0} ms   {after:.1} m/s");
        assert!(l.did(Trick::WallrunDash), "{ms}: {:?}", l.tricks());
        if ms <= 180.0 {
            assert!((17.0..=19.2).contains(&after), "{after} m/s at {ms} ms");
        }
        assert!(after <= last + 0.02 && after > JOG + 0.8, "holding on longer must be worth less: {after} at {ms} ms");
        last = after;
        let d = l.p.last_dash.expect("nothing for the HUD");
        assert!((d.ms - ms).abs() < 9.0 && (d.to - after).abs() < 0.1 && !d.charged, "{d:?}");
    }
    // Below 13.5 m/s bare sprint -> kicks instead of dashing!
    let mut slow = running(10.7, 0.0, 0.06);
    dash(&mut slow);
    assert!(slow.did(Trick::WallKick) && !slow.did(Trick::WallrunDash));
}

#[test]
fn a_dash_goes_where_the_keys_or_the_view_point() {
    // Running toward -Z with the wall on +X, looking along it. With W held it goes where
    // the view points, whatever else is pressed; without it the keys choose. S and A
    // are pressed a moment before Up, as real fingers do.
    for (name, keys, want) in [
        ("W", Vec2::Y, Vec3::NEG_Z),
        ("A", Vec2::NEG_X, Vec3::NEG_X),
        ("W+A", Vec2::new(-1.0, 1.0), Vec3::NEG_Z),
        ("S+A", Vec2::new(-1.0, -1.0), Vec3::new(-1.0, 0.0, 1.0)),
        ("S", Vec2::NEG_Y, Vec3::Z),
    ] {
        let mut l = running(14.0, 0.0, 0.06);
        l.input.wish = keys;
        l.run(0.04);
        let (before, after) = dash(&mut l);
        let off = heading(&l).dot(want.normalize()).clamp(-1.0, 1.0).acos().to_degrees();
        println!("{name:<4} {before:.1} -> {after:.1} m/s, {off:.0} degrees off");
        assert!(l.did(Trick::WallrunDash) && after > before + 2.5, "{name}: {:?} {before} -> {after}", l.tricks());
        assert!(off < 16.0, "{name} went {} instead of {want}", heading(&l));
        assert!(l.p.vel.x < 0.0, "never into the wall");
    }
    // Into the wall there is nowhere to go: it slides out along it.
    let mut l = running(14.0, 0.0, 0.06);
    l.input.wish = Vec2::X;
    let (before, after) = dash(&mut l);
    assert!(after > before + 2.5 && l.p.vel.x < 0.0);
    // No keys: the camera decides.
    for yaw in [0.0, 0.5, FRAC_PI_2, 2.0] {
        let mut l = running(14.0, 0.0, 0.06);
        l.input.wish = Vec2::ZERO;
        l.input.yaw = yaw;
        let (before, after) = dash(&mut l);
        assert!(after > before + 2.5 && heading(&l).dot(look_flat(yaw)) > 0.95, "looking {yaw}: went {}", heading(&l));
    }
}

#[test]
fn dashes_add_less_the_faster_they_start() {
    let tune = Tuning::default();
    for gain in [tune.dash_bare, tune.dash_charged, tune.mag_dash] {
        let (mut out, mut added) = (0.0, f32::MAX);
        for v in [8.0f32, 10.7, 14.0, 18.0, 22.0, 27.0, 33.0] {
            let to = kick(&tune, v, gain);
            assert!(to > out && to - v <= added + 1e-4 && to > v + 0.5, "{v} -> {to}");
            (out, added) = (to, to - v);
        }
    }
    // Bare dashes one after another do not run away.
    let mut v = JOG;
    for _ in 0..4 {
        let mut l = running(v, 0.0, 0.06);
        v = dash(&mut l).1;
    }
    println!("four bare dashes in a row reach {v:.1} m/s");
    assert!(v < 32.0);
}

#[test]
fn speed_going_in_is_kept_and_fades_over_the_run() {
    for speed in [12.0, 20.0, 30.0] {
        let mut l = running(speed, 0.0, 0.02);
        let along = |l: &Lab| -l.p.vel.z;
        let entry = along(&l);
        assert!((entry / speed - 1.0).abs() < 0.03, "{speed} came in as {entry}");
        l.run(0.6);
        let half = along(&l);
        l.run(0.6);
        let end = along(&l);
        assert!(l.p.state.is_wallrun(), "{:?}", l.p.state);
        println!("wallrun at {speed:.0}: {entry:.1}, after 0.6 s {half:.1}, after 1.2 s {end:.1} m/s");
        assert!(half < entry && end < half && end > entry * 0.7);
    }
}

// --- the chains --------------------------------------------------------------------

/// Speed after a bare dash out of an ordinary run.
fn bare() -> f32 {
    let mut l = running(JOG, 0.0, 0.06);
    dash(&mut l).1
}

/// Back to a wall in midair with another on the right: charge, off the first and
/// straight onto the second, dash.
fn charged_slj() -> Lab {
    let walls = [right_wall(), slab([-20.0, -60.0, 1.0], [1.6, 60.0, 5.0])];
    let mut l = midair(&walls, Vec3::new(0.85, 0.0, 0.2), Vec3::Y * 2.0);
    l.input.wish = Vec2::Y;
    l.input.charge = true;
    l.tap_jump();
    l.input.charge = false;
    assert!(l.did(Trick::Slj), "{:?}", l.tricks());
    l.run(0.1);
    assert!(reach_for(&mut l, 1.0, 0.0, 0.4), "{:?} {}", l.tricks(), l.p.vel);
    l.run(0.05);
    dash(&mut l);
    l
}

/// Off a roof edge at a run with a charged long jump, onto the wall, dash.
fn charged_long_jump() -> Lab {
    let floor = slab([-10.0, -2.0, -6.0], [1.6, 0.0, 14.0]);
    let mut l = Lab::new(&[right_wall(), floor], Vec3::new(0.6, 0.05, 8.0));
    l.forward().until(3.0, |p| p.pos.z < -5.2);
    l.input.charge = true;
    l.tap_jump();
    l.input.charge = false;
    assert!(l.did(Trick::LongJump), "{:?}", l.tricks());
    l.run(0.1);
    assert!(reach_for(&mut l, 1.0, 0.0, 0.6), "{:?} {}", l.tricks(), l.p.vel);
    l.run(0.05);
    dash(&mut l);
    l
}

/// Sprinting off something, a forward downshift, and the wall on the way down.
fn downshift(then_dash: bool) -> Lab {
    let mut l = midair(&[right_wall()], Vec3::new(0.85, 0.0, 0.0), Vec3::new(0.0, 1.0, -RUN));
    l.p.downshift_mode = DownshiftMode::New;
    l.input.wish = Vec2::Y;
    l.input.charge = true;
    l.tick();
    l.input.crouch = true;
    l.tick();
    (l.input.charge, l.input.crouch) = (false, false);
    assert!(l.did(Trick::Downshift));
    if then_dash {
        l.run(0.08);
        assert!(reach_for(&mut l, 1.0, 0.0, 0.3), "a dive has to reach the wall: {:?} {}", l.tricks(), l.p.vel);
        l.run(0.05);
        dash(&mut l);
    }
    l
}

#[test]
fn speed_comes_from_the_setup_not_from_the_wall() {
    let bare = bare();
    let slj = charged_slj();
    let long = charged_long_jump();
    let (twice, ..) = double();
    let (coiled, ..) = coil();
    let dove = downshift(true);
    let mag = mag();
    let hook = grapple();
    let v = |l: &Lab| l.p.speed();
    println!("bare dash          {bare:.1} m/s");
    for (name, l) in [("SLJ", &slj), ("long jump", &long), ("double", &twice), ("coil, SLJ", &coiled), ("new downshift", &dove), ("mag dash", &mag), ("grapple dash", &hook)] {
        println!("{name:<18} {:.1} m/s   {:?}", v(l), l.tricks().last().unwrap());
    }
    assert!((17.0..=19.2).contains(&bare));
    for l in [&slj, &long, &coiled, &dove] {
        assert!((20.0..=33.0).contains(&v(l)), "{} {:?}", v(l), l.tricks());
        assert!(l.p.last_dash.unwrap().charged);
    }
    assert!((23.5..=28.0).contains(&v(&mag)) && (24.0..=29.0).contains(&v(&hook)));
    // The order that matters: a jog off a wall, a charged jump off one, the rail.
    assert!(bare + 3.0 < v(&slj) && v(&slj) + 2.5 < v(&mag) && v(&mag) < v(&hook) + 1.0);
    assert!(v(&mag) > v(&twice));
    assert!(slj.did(Trick::ChargedDash) && dove.did(Trick::DownshiftDash));
}

#[test]
fn a_new_downshift_loses_nothing_on_a_wall_over_a_rail_or_on_landing() {
    // Its push, all of it, onto a wall and out again.
    let push = downshift(false).p.speed();
    let out = downshift(true);
    let d = out.p.last_dash.unwrap();
    println!("downshift {push:.1} m/s, on the wall {:.1}, dash {:.1}", d.from, d.to);
    assert!(push > RUN + 5.5 && d.from > push * 0.96 && d.to > push + 3.0);
    // Down onto a rail in Speed mode: over it and into a slide.
    let floor = [slab([-60.0, -2.0, -300.0], [60.0, 0.0, 60.0]), slab([-60.0, 0.0, -12.4], [60.0, 1.0, -12.0])];
    let mut l = Lab::new(&floor, Vec3::new(0.0, 6.5, -6.2));
    l.p = PlayerSim::new(Vec3::new(0.0, 6.5, -6.2), 0.0);
    l.p.vel = Vec3::new(0.0, 0.0, -RUN);
    (l.p.downshift_mode, l.p.vault_mode) = (DownshiftMode::New, VaultMode::Speed);
    l.input = MoveInput { wish: Vec2::Y, charge: true, ..Default::default() };
    l.tick();
    l.input.crouch = true;
    l.tick();
    (l.input.charge, l.input.crouch) = (false, false);
    l.vaults = true;
    l.until(1.0, |p| p.state == MoveState::Vault);
    l.input.down = true;
    l.until(1.5, |p| p.state == MoveState::Slide);
    println!("downshift, speed vault, slide: {:.1} m/s", l.p.speed());
    assert!(l.did(Trick::SpeedVault) && l.p.speed() > push);
    // And straight down to the floor: roll, slide.
    let mut l = Lab::new(&[runway(400.0)], Vec3::new(0.0, 0.05, 0.0));
    l.p = PlayerSim::new(Vec3::Y * 9.0, 0.0);
    l.p.vel = Vec3::new(0.0, 0.0, -RUN);
    l.p.downshift_mode = DownshiftMode::New;
    l.input = MoveInput { wish: Vec2::Y, charge: true, ..Default::default() };
    l.tick();
    l.input.crouch = true;
    l.tick();
    l.input = MoveInput { wish: Vec2::Y, down: true, ..Default::default() };
    l.until(1.5, |p| p.state == MoveState::Slide);
    println!("downshift, roll, slide: {:.1} m/s", l.p.speed());
    assert!(l.did(Trick::Roll) && l.p.speed() >= push && l.p.health == 100.0);
}

// --- charge ------------------------------------------------------------------------

#[test]
fn charge_is_a_short_window_and_then_a_wait() {
    let mut l = Lab::full_speed(&[runway(900.0)]);
    let tune = l.tune;
    assert_eq!(l.p.charge_bar(&tune), (0.0, 1.0), "ready");
    l.input.charge = true;
    l.tick();
    l.run(0.25);
    let (left, _) = l.p.charge_bar(&tune);
    assert!((0.4..0.6).contains(&left), "half the window is left: {left}");
    // Holding the key does not keep it: half a second, then it has to come back.
    l.run(0.3);
    assert!(l.p.charge_bar(&tune).0 == 0.0 && l.p.charge_bar(&tune).1 < 0.1);
    l.tap_jump();
    assert!(!l.did(Trick::HighJump), "the window was shut");
    l.until(2.0, |p| p.grounded);
    // Pressing again too soon does nothing at all, and says so.
    l.input.charge = false;
    l.tick();
    l.input.charge = true;
    l.tick();
    assert!(l.log.contains(&MoveEvent::Denied(Denied::Charge)));
    l.tap_jump();
    assert!(!l.did(Trick::HighJump) && !l.did(Trick::LongJump));
    l.input.charge = false;
    l.run(1.4);
    assert_eq!(l.p.charge_bar(&tune), (0.0, 1.0));
    l.input.charge = true;
    l.tick();
    l.run(0.4);
    l.tap_jump();
    assert!(l.did(Trick::HighJump), "anywhere inside the window counts");
    assert_eq!(l.p.charge_bar(&tune).0, 0.0, "and it is used up");
}

#[test]
fn charge_cannot_be_spammed() {
    // Charge hammered eight times a second and Up on every landing for ten seconds.
    let mut l = Lab::full_speed(&[runway(900.0)]);
    let mut plain = 0;
    for k in 0..1200 {
        l.input.charge = k % 15 < 7;
        l.input.jump = l.p.grounded;
        l.tick();
        plain += l.log.last().is_some_and(|e| *e == MoveEvent::Jump) as u32;
    }
    let high = l.tricks().iter().filter(|t| **t == Trick::HighJump).count();
    println!("ten seconds of hammering: {high} high jumps, {plain} plain ones");
    assert!((3..=6).contains(&high) && plain > 0, "{high}");
    // In midair it is no better: one wall jump, then the wait.
    let mut l = charged_slj();
    l.input.charge = true;
    l.input.crouch = true;
    l.tick();
    assert!(!l.did(Trick::Downshift), "charge was just spent on the wall jump");
}

fn double() -> (Lab, f32, f32) {
    let mut l = running(12.0, 0.0, 0.25);
    l.input.yaw = PI;
    l.input.quickturn = true;
    l.tick();
    l.input.quickturn = false;
    assert_eq!(l.p.state, MoveState::WallrunL, "{:?}", l.tricks());
    l.run(0.05);
    let (b, a) = dash(&mut l);
    (l, b, a)
}

#[test]
fn double_wallrun_dash() {
    let (l, before, after) = double();
    println!("double wallrun dash {before:.1} -> {after:.1} m/s");
    assert!(l.did(Trick::DoubleWallrun) && l.did(Trick::DoubleWallrunDash));
    assert!(after > bare() + 0.5 && l.p.vel.z > 0.0, "faster, and back the way it came");
}

#[test]
fn drop_dash() {
    // Off a wall behind, then a fall down to just before no run can start.
    let walls = [right_wall(), slab([-20.0, -60.0, 1.0], [1.6, 60.0, 5.0])];
    let mut l = midair(&walls, Vec3::new(0.85, 0.0, 0.2), Vec3::Y * 2.0);
    l.input.wish = Vec2::Y;
    l.input.charge = true;
    l.tap_jump();
    l.input.charge = false;
    assert!(l.did(Trick::Slj));
    l.until(2.0, |p| p.vel.y < -12.5);
    assert!(reach_for(&mut l, 1.0, 0.0, 0.2), "{} {:?}", l.p.vel, l.tricks());
    l.run(0.05);
    let (before, after) = dash(&mut l);
    println!("SLJ, fall, drop dash: {before:.1} -> {after:.1} m/s");
    assert!(l.did(Trick::DropDash));
    assert!(after > charged_slj().p.speed() + 1.0);
    // Past the cutoff there is no run to dash from.
    let mut l = midair(&walls, Vec3::new(0.8, 0.0, -2.0), Vec3::new(0.0, -16.0, -12.0));
    assert!(!reach_for(&mut l, 1.0, 0.0, 0.3));
}

/// Coil, a wall jump, and onto the wall.
fn coil() -> (Lab, f32, f32) {
    let walls = [right_wall(), slab([-20.0, -60.0, 1.0], [1.6, 60.0, 5.0])];
    let mut l = midair(&walls, Vec3::new(0.85, 0.0, 0.2), Vec3::Y * 5.0);
    l.input.down = true;
    l.run(0.08);
    assert_eq!(l.p.state, MoveState::Coil);
    l.input.down = false;
    l.input.wish = Vec2::Y;
    l.input.charge = true;
    l.tap_jump();
    l.input.charge = false;
    assert!(l.did(Trick::Slj), "{:?}", l.tricks());
    l.run(0.1);
    assert!(reach_for(&mut l, 1.0, 0.0, 0.4), "{:?} {}", l.tricks(), l.p.vel);
    l.run(0.05);
    let (b, a) = dash(&mut l);
    (l, b, a)
}

#[test]
fn coil_dash() {
    let (l, before, after) = coil();
    println!("coil, SLJ, coil dash: {before:.1} -> {after:.1} m/s");
    assert!(l.did(Trick::CoilDash), "{:?}", l.tricks());
    assert!(after > charged_slj().p.speed() + 1.0);
}

/// Put a rail in the way of someone at dash speed, on the ground, in Speed mode,
/// and follow it into a slide while the view swings by `turn`.
fn over_and_slide(l: &mut Lab, turn: f32) -> (f32, f32, f32) {
    l.world = shared::BoxWorld::new(&[slab([-300.0, -2.0, -500.0], [300.0, 0.0, 300.0]), slab([-300.0, 0.0, -30.3], [300.0, 0.9, -30.0])]);
    let speed = l.p.speed();
    l.p.pos = Vec3::new(0.0, 0.6, -30.0 + 2.0 + speed * 0.35);
    l.p.vel = Vec3::new(0.0, -1.0, -speed);
    l.p.vault_mode = VaultMode::Speed;
    l.input = MoveInput { wish: Vec2::Y, ..Default::default() };
    l.vaults = true;
    l.until(2.0, |p| p.state == MoveState::Vault);
    let before = l.p.speed();
    l.input.yaw = turn;
    l.input.down = true;
    l.until(1.5, |p| p.state == MoveState::Slide);
    let slide = l.p.speed();
    l.run(1.0);
    assert_eq!(l.p.state, MoveState::Slide, "a long slide, not a stop");
    let off = heading(l).dot(look_flat(turn)).clamp(-1.0, 1.0).acos();
    assert!(off < 0.12, "momentum did not follow the view: {off}");
    (before.max(speed), slide, l.p.speed())
}

#[test]
fn every_dash_survives_a_speed_vault_and_a_slide() {
    let row = |name: &str, mut l: Lab, vault: Trick| {
        let dash = l.p.speed();
        let (at, slide, later) = over_and_slide(&mut l, 0.5);
        println!("{name:<16} {dash:.1} m/s, over the rail and sliding at {slide:.1}, one second on {later:.1}");
        assert!(l.did(vault), "{name}: {vault:?} missing in {:?}", l.tricks());
        assert!(at >= dash * 0.99, "{name} lost speed before the rail: {dash} -> {at}");
        assert!(slide >= dash * 1.03, "{name}: {dash} -> {slide}");
        assert!(later > slide - 4.6, "{name} slide died: {slide} -> {later}");
        slide
    };
    let mut l = running(12.0, 0.0, 0.06);
    dash(&mut l);
    let wallrun = row("wallrun dash", l, Trick::SpeedVault);
    row("SLJ dash", charged_slj(), Trick::SpeedVault);
    row("downshift dash", downshift(true), Trick::SpeedVault);
    let doubled = row("double wallrun", double().0, Trick::SpeedVault);
    let coiled = row("coil dash", coil().0, Trick::CoilVaultDash);
    let mag = row("mag dash", mag(), Trick::MagVaultDash);
    let hook = row("grapple dash", grapple(), Trick::GrappleVaultDash);
    assert!(doubled > wallrun + 0.3 && coiled > wallrun + 1.0);
    assert!(mag > coiled && hook > coiled);
}

fn mag() -> Lab {
    let mut l = midair(&[right_wall()], Vec3::new(0.7, 0.0, 0.0), Vec3::new(0.0, -1.0, -11.0));
    l.p.loadout.left = LeftGear::MagRail;
    l.input.wish = Vec2::Y;
    l.input.yaw = 0.25;
    l.input.left = true;
    l.tick();
    l.input.left = false;
    l.run(0.05);
    let before = 11.0;
    l.tap_jump();
    println!("mag dash {before:.1} -> {:.1} m/s", l.p.speed());
    assert!(l.did(Trick::MagDash) && l.p.speed() > before + 9.5, "{:?}", l.tricks());
    l
}

fn grapple() -> Lab {
    let mut l = midair(&[slab([-10.0, 4.0, -18.0], [10.0, 20.0, -12.0])], Vec3::ZERO, Vec3::new(0.0, 2.0, -10.7));
    l.p.loadout.left = LeftGear::Grappler;
    l.input.wish = Vec2::Y;
    l.input.pitch = 0.25;
    l.input.left = true;
    l.run(0.06);
    l.tap_jump();
    println!("grapple dash 10.7 -> {:.1} m/s", l.p.speed());
    assert!(l.did(Trick::GrappleDash) && l.p.speed() > 10.7 + 9.5, "{:?}", l.tricks());
    l
}
