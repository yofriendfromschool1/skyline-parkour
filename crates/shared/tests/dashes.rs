//! Dashes: speed out of a wall, multiplied, and every chain that carries it on.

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

#[test]
fn an_early_dash_multiplies_speed_like_the_classic() {
    println!("held     factor   10.7 m/s becomes");
    let mut last = f32::MAX;
    for ms in [25.0, 40.0, 64.0, 100.0, 140.0, 180.0, 250.0, 330.0, 420.0] {
        let mut l = running(10.7, 0.0, ms / 1000.0);
        let (before, after) = dash(&mut l);
        let k = after / before;
        println!("{ms:3.0} ms   x{k:.2}    {after:.1} m/s");
        assert!(l.did(Trick::WallrunDash), "{ms}: {:?}", l.tricks());
        if ms <= 180.0 {
            assert!((1.6..=2.0).contains(&k), "x{k} at {ms} ms");
        }
        assert!(k <= last + 1e-3 && k > 1.1, "holding on longer must be worth less: x{k} at {ms} ms");
        last = k;
        let d = l.p.last_dash.expect("nothing for the HUD");
        assert!((d.ms - ms).abs() < 9.0 && (d.to - after).abs() < 0.1, "{d:?}");
    }
}

#[test]
fn a_dash_goes_where_the_keys_or_the_view_point() {
    // Running toward -Z with the wall on +X, looking along it. S and A are pressed
    // a moment before Up, as real fingers do.
    for (name, keys, want) in [
        ("W", Vec2::Y, Vec3::NEG_Z),
        ("A", Vec2::NEG_X, Vec3::NEG_X),
        ("W+A", Vec2::new(-1.0, 1.0), Vec3::new(-1.0, 0.0, -1.0)),
        ("S+A", Vec2::new(-1.0, -1.0), Vec3::new(-1.0, 0.0, 1.0)),
        ("S", Vec2::NEG_Y, Vec3::Z),
    ] {
        let mut l = running(12.0, 0.0, 0.06);
        l.input.wish = keys;
        l.run(0.04);
        let (before, after) = dash(&mut l);
        let off = heading(&l).dot(want.normalize()).clamp(-1.0, 1.0).acos().to_degrees();
        println!("{name:<4} {before:.1} -> {after:.1} m/s, {off:.0} degrees off");
        assert!(l.did(Trick::WallrunDash) && after > before * 1.55, "{name}: {:?} {before} -> {after}", l.tricks());
        assert!(off < 16.0, "{name} went {} instead of {want}", heading(&l));
        assert!(l.p.vel.x < 0.0, "never into the wall");
    }
    // Into the wall there is nowhere to go: it slides out along it.
    let mut l = running(12.0, 0.0, 0.06);
    l.input.wish = Vec2::X;
    let (before, after) = dash(&mut l);
    assert!(after > before * 1.55 && l.p.vel.x < 0.0);
    // No keys: the camera decides.
    for yaw in [0.0, 0.5, FRAC_PI_2, 2.0] {
        let mut l = running(12.0, 0.0, 0.06);
        l.input.wish = Vec2::ZERO;
        l.input.yaw = yaw;
        let (before, after) = dash(&mut l);
        assert!(after > before * 1.55 && heading(&l).dot(look_flat(yaw)) > 0.95, "looking {yaw}: went {}", heading(&l));
    }
}

#[test]
fn dashes_scale_with_the_speed_brought_in() {
    let tune = Tuning::default();
    let k = dash_factor(&tune, 0.05);
    let mut last = 0.0;
    for v in [8.0f32, 10.7, 14.0, 18.0, 22.0, 27.0, 33.0, 38.0] {
        let out = dash_speed(&tune, v, k);
        println!("{v:.1} -> {out:.1} m/s (x{:.2})", out / v);
        assert!(out > v + 5.0 && out > last, "a dash at {v} m/s has to be felt");
        last = out;
    }
    assert!(last <= tune.dash_cap && dash_speed(&tune, 60.0, k) == 60.0, "a cap, never a brake");
    // The same through the controller: dash, then dash again off the next wall.
    let mut l = running(10.7, 0.0, 0.06);
    let (start, one) = dash(&mut l);
    let mut l = running(one, 0.0, 0.06);
    let (_, two) = dash(&mut l);
    println!("two dashes in a row: {start:.1} -> {one:.1} -> {two:.1} m/s");
    assert!(one > start * 1.6 && two > one + 6.0);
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

fn plain() -> f32 {
    let mut l = running(12.0, 0.0, 0.06);
    let (b, a) = dash(&mut l);
    a / b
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
    println!("double wallrun dash {before:.1} -> {after:.1} m/s, x{:.2} against x{:.2}", after / before, plain());
    assert!(l.did(Trick::DoubleWallrun) && l.did(Trick::DoubleWallrunDash));
    assert!(after / before > plain() + 0.05 && l.p.vel.z > 0.0, "faster, and back the way it came");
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
    println!("SLJ, fall, drop dash: {before:.1} -> {after:.1} m/s, x{:.2}", after / before);
    assert!(l.did(Trick::DropDash));
    assert!(after / before > plain() + 0.1);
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
    println!("coil, SLJ, coil dash: {before:.1} -> {after:.1} m/s, x{:.2}", after / before);
    assert!(l.did(Trick::CoilDash), "{:?}", l.tricks());
    assert!(after / before > plain() + 0.1);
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
        assert!(later > slide - 4.0, "{name} slide died: {slide} -> {later}");
        slide
    };
    let mut l = running(12.0, 0.0, 0.06);
    dash(&mut l);
    let wallrun = row("wallrun dash", l, Trick::SpeedVault);
    let doubled = row("double wallrun", double().0, Trick::SpeedVault);
    let coiled = row("coil dash", coil().0, Trick::CoilVaultDash);
    let mag = row("mag dash", mag(), Trick::MagVaultDash);
    let hook = row("grapple dash", grapple(), Trick::GrappleVaultDash);
    assert!(doubled > wallrun + 0.3 && coiled > wallrun + 1.0);
    assert!(mag > 19.5 && hook > 19.5);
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
    assert!(l.did(Trick::MagDash) && l.p.speed() > before * 1.65, "{:?}", l.tricks());
    l
}

fn grapple() -> Lab {
    let mut l = midair(&[slab([-10.0, 6.0, -40.0], [10.0, 20.0, -34.0])], Vec3::ZERO, Vec3::new(0.0, 2.0, -10.7));
    l.p.loadout.left = LeftGear::Grappler;
    l.input.wish = Vec2::Y;
    l.input.pitch = 0.25;
    l.input.left = true;
    l.run(0.06);
    l.tap_jump();
    println!("grapple dash 10.7 -> {:.1} m/s", l.p.speed());
    assert!(l.did(Trick::GrappleDash) && l.p.speed() > 10.7 * 1.6, "{:?}", l.tricks());
    l
}
