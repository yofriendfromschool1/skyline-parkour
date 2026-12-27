//! Equipment tests: what each piece adds, and where its limits are.

mod common;
use common::*;
use shared::glam::{Vec2, Vec3};
use shared::loadout::*;
use shared::movement::*;
use shared::world::*;
use std::f32::consts::PI;

fn wearing(l: &mut Lab, left: LeftGear) {
    l.p.loadout.left = left;
}

/// Beside a tall wall on the right, high above anything, moving along it.
fn air_by_wall(left: LeftGear, vel: Vec3) -> Lab {
    let wall = slab([1.6, -300.0, -400.0], [5.0, 200.0, 100.0]);
    let far = slab([-60.0, -302.0, -400.0], [60.0, -300.0, 100.0]);
    let mut l = Lab::new(&[wall, far], Vec3::new(0.7, 0.0, 0.0));
    l.p = PlayerSim::new(Vec3::new(0.7, 0.0, 0.0), 0.0);
    l.p.vel = vel;
    wearing(&mut l, left);
    l
}

fn tap_left(l: &mut Lab) {
    l.input.left = false;
    l.tick();
    l.input.left = true;
    l.tick();
    l.input.left = false;
}

#[test]
fn mag_bounce_launches_off_walls() {
    // Looking along the wall: angled off it. Looking away: straight out.
    let mut l = air_by_wall(LeftGear::MagRail, Vec3::new(0.0, -3.0, -10.0));
    tap_left(&mut l);
    println!("mag bounce along {:.1}", l.p.vel);
    assert!(l.did(Trick::MagBounce));
    assert!(l.p.vel.x < -3.0 && l.p.vel.z < -5.0 && l.p.vel.y > 8.5, "{}", l.p.vel);
    assert!(l.log.iter().any(|e| matches!(e, MoveEvent::Spark(_))));

    let mut l = air_by_wall(LeftGear::MagRail, Vec3::new(0.0, -3.0, -10.0));
    l.input.yaw = PI * 0.5; // look -X, away from the wall
    tap_left(&mut l);
    assert!(l.p.vel.x < -8.0 && l.p.vel.z.abs() < 3.0, "{}", l.p.vel);
}

#[test]
fn mag_bounce_needs_a_wall_and_the_rail() {
    let mut l = air_by_wall(LeftGear::MagRail, Vec3::ZERO);
    l.p.pos.x = -8.0;
    tap_left(&mut l);
    assert!(!l.did(Trick::MagBounce) && l.log.contains(&MoveEvent::GearDenied));
    let mut l = air_by_wall(LeftGear::None, Vec3::ZERO);
    tap_left(&mut l);
    assert!(l.tricks().is_empty());
}

#[test]
fn lethal_falls_block_the_bounce_unless_charged() {
    let mut l = air_by_wall(LeftGear::MagRail, Vec3::new(0.0, -33.0, -6.0));
    tap_left(&mut l);
    assert!(!l.did(Trick::MagBounce) && l.log.contains(&MoveEvent::GearDenied));
    // Charge pressed just before: caught.
    let mut l = air_by_wall(LeftGear::MagRail, Vec3::new(0.0, -33.0, -6.0));
    l.input.charge = true;
    l.run(0.1);
    tap_left(&mut l);
    assert!(l.did(Trick::MagBounce) && l.p.vel.y > 8.0, "{:?} {}", l.tricks(), l.p.vel);
}

#[test]
fn infinite_mag_bounce_climbs_a_single_wall() {
    // Bounce out, steer back in, bounce again: always possible, never free.
    let mut l = air_by_wall(LeftGear::MagRail, Vec3::ZERO);
    let start = l.p.pos.y;
    let mut bounces = 0;
    for _ in 0..(12.0 / shared::SIM_DT) as usize {
        l.input.wish = Vec2::Y;
        l.input.yaw = -PI * 0.5; // face the wall
        l.input.left = l.p.pos.x > 0.4 && l.p.vel.y < 1.0 && l.p.left_cooldown() == 0.0 && !l.input.left;
        l.tick();
        bounces = l.tricks().iter().filter(|t| **t == Trick::MagBounce).count();
    }
    println!("{bounces} bounces, {:.1} m up", l.p.pos.y - start);
    assert!(bounces >= 6 && l.p.pos.y > start, "{bounces} bounces, {}", l.p.pos.y - start);
}

#[test]
fn mag_dash_is_the_fast_way_off_a_wall() {
    let mut l = air_by_wall(LeftGear::MagRail, Vec3::new(0.0, -2.0, -11.0));
    l.input.yaw = 0.25;
    l.input.wish = Vec2::Y;
    tap_left(&mut l);
    l.run(0.1);
    l.input.jump = true;
    l.tick();
    println!("mag dash 11.0 -> {:.1} m/s", l.p.speed());
    assert!(l.did(Trick::MagDash));
    assert!(l.p.speed() > 17.5 && l.p.vel.y < 5.0, "{}", l.p.vel);
    // It used up the wallrun on that side.
    l.p.pos.x = 0.9;
    l.input.yaw = -0.1;
    l.run(0.5);
    assert!(!l.did(Trick::Wallrun), "{:?}", l.tricks());

    // Too late is just a bounce.
    let mut l = air_by_wall(LeftGear::MagRail, Vec3::new(0.0, -2.0, -11.0));
    l.input.yaw = 0.25;
    tap_left(&mut l);
    l.run(0.5);
    l.input.jump = true;
    l.run(0.05);
    assert!(!l.did(Trick::MagDash));
}

#[test]
fn mag_boost_and_mag_jump_link_techniques() {
    // Climb boost, then the rail off the wall behind.
    let walls = [slab([-10.0, 0.0, -14.0], [10.0, 90.0, -10.0]), slab([-10.0, 0.0, -6.4], [10.0, 90.0, -2.4]), runway(60.0)];
    let mut l = Lab::new(&walls, Vec3::new(0.0, 0.05, -8.6));
    wearing(&mut l, LeftGear::MagRail);
    l.input.wish = Vec2::Y;
    l.input.jump = true;
    l.until(1.0, |p| p.state == MoveState::WallClimb);
    l.run(0.05);
    l.input.pitch = 0.9;
    l.kick(PI);
    assert!(l.did(Trick::Wcb));
    l.until(1.0, |p| p.pos.z > -7.6);
    tap_left(&mut l);
    println!("mag boost up at {:.1} m/s", l.p.vel.y);
    assert!(l.did(Trick::MagBoost), "{:?}", l.tricks());
    assert!(l.p.vel.y > 12.5);

    // Back to the wall, static long jump along it, then the rail.
    let mut l = air_by_wall(LeftGear::MagRail, Vec3::Y * 2.0);
    l.input.yaw = PI * 0.5;
    l.input.wish = Vec2::X;
    l.input.charge = true;
    l.tap_jump();
    assert!(l.did(Trick::Slj));
    l.run(0.1);
    tap_left(&mut l);
    println!("mag jump {:.1} m/s", l.p.speed());
    assert!(l.did(Trick::MagJump), "{:?}", l.tricks());
    assert!(l.p.speed() > 15.0);
}

#[test]
fn rail_and_clamp_run_walls_half_again_as_long() {
    let time = |left: LeftGear| {
        let mut l = wallrun_lab(true);
        wearing(&mut l, left);
        l.until(1.0, |p| p.state.is_wallrun());
        l.input.yaw = 0.0;
        l.until(6.0, |p| !p.state.is_wallrun())
    };
    let (bare, rail, clamp) = (time(LeftGear::None), time(LeftGear::MagRail), time(LeftGear::Clamp));
    println!("wallrun {bare:.2} s, rail {rail:.2} s, clamp {clamp:.2} s");
    assert!((rail / bare - 1.5).abs() < 0.05 && (clamp / bare - 1.5).abs() < 0.05);
}

#[test]
fn rail_holds_height_on_left_walls_only() {
    let drop = |right: bool, left: LeftGear| {
        let mut l = wallrun_lab(right);
        wearing(&mut l, left);
        l.until(1.0, |p| p.state.is_wallrun());
        let y = l.p.pos.y;
        l.input.yaw = 0.0;
        l.run(1.3);
        l.p.pos.y - y
    };
    assert!(drop(false, LeftGear::MagRail) > drop(false, LeftGear::None) + 1.5);
    // On the right it is only the longer run that sinks less.
    assert!(drop(false, LeftGear::MagRail) > drop(true, LeftGear::MagRail) + 0.5);
}

#[test]
fn rail_hangs_for_as_long_as_it_is_held() {
    let mut l = wallrun_lab(false);
    wearing(&mut l, LeftGear::MagRail);
    l.until(1.0, |p| p.state == MoveState::WallrunL);
    l.input.yaw = 0.0;
    l.run(0.4);
    l.input.left = true;
    l.run(0.4);
    let y = l.p.pos.y;
    l.run(12.0);
    assert_eq!(l.p.state, MoveState::MagHang);
    assert!((l.p.pos.y - y).abs() < 0.02, "slipped {}", y - l.p.pos.y);
    // Crouch slides down, letting go resumes the run, jump dashes off.
    l.input.down = true;
    l.run(0.6);
    assert_eq!(l.p.state, MoveState::WallSlide);
    assert!(y - l.p.pos.y > 3.0);
    l.input.down = false;
    l.run(0.3);
    l.input.left = false;
    l.tick();
    assert_eq!(l.p.state, MoveState::WallrunL);
    assert!(l.p.speed() > 9.0);
    l.input.left = true;
    l.run(0.2);
    l.input.yaw = -0.4;
    l.tap_jump();
    assert!(l.did(Trick::MagDash) && l.p.vel.x > 3.0, "{:?} {}", l.tricks(), l.p.vel);
}

#[test]
fn mag_vault_dash() {
    let course = [runway(200.0), slab([1.4, 0.0, -30.0], [5.0, 40.0, 8.0]), slab([-20.0, 0.0, -45.4], [20.0, 0.9, -45.0])];
    let mut l = Lab::full_speed(&course);
    l.p.vault_mode = VaultMode::Speed;
    wearing(&mut l, LeftGear::MagRail);
    l.until(3.0, |p| p.pos.z < -20.0);
    l.p.pos.x = 0.8;
    l.tap_jump();
    l.run(0.1);
    l.input.yaw = 0.05;
    tap_left(&mut l);
    l.run(0.05);
    l.input.jump = true;
    l.tick();
    l.input.jump = false;
    assert!(l.did(Trick::MagDash));
    l.input.yaw = 0.0;
    l.until(3.0, |p| p.state == MoveState::Vault);
    assert!(l.did(Trick::MagVaultDash), "{:?}", l.tricks());
    assert!(l.p.speed() > 19.0, "{}", l.p.speed());
}

#[test]
fn rail_rides_cables_both_ways() {
    let zip = Zipline { a: Vec3::new(0.0, 12.0, -60.0), b: Vec3::new(0.0, 2.6, 0.0) };
    let course = [slab([-5.0, -2.0, -6.0], [5.0, 0.0, 14.0]), slab([-9.0, -20.0, -110.0], [9.0, 8.6, -56.0])];
    let ride = |left: LeftGear| {
        let mut l = Lab::with(&course, Features::new(vec![], vec![], vec![zip]), Vec3::new(0.0, 0.05, 5.0));
        wearing(&mut l, left);
        l.input.wish = Vec2::Y;
        l.input.pitch = 0.2;
        l.until(3.0, |p| p.pos.z < -3.0);
        l.tap_jump();
        l.run(4.5);
        l
    };
    let up = ride(LeftGear::MagRail);
    assert!(up.did(Trick::Zipline) && up.p.pos.y > 7.0 && up.p.pos.z < -50.0, "{}", up.p.pos);
    let bare = ride(LeftGear::None);
    assert!(bare.p.pos.y < 5.0, "no rail, no ride uphill: {}", bare.p.pos);
}

// --- winch grappler --------------------------------------------------------------

fn grapple_lab() -> Lab {
    let beam = slab([-10.0, 18.0, -40.0], [10.0, 26.0, -34.0]);
    let course = [slab([-5.0, -2.0, -8.0], [5.0, 0.0, 10.0]), beam, slab([-50.0, -42.0, -200.0], [50.0, -40.0, 50.0])];
    let mut l = Lab::new(&course, Vec3::new(0.0, 0.05, 6.0));
    wearing(&mut l, LeftGear::Grappler);
    l.forward().until(3.0, |p| p.pos.z < -7.0);
    l.tap_jump();
    l.input.pitch = 0.62;
    l.run(0.15);
    l
}

#[test]
fn grappler_pulls_and_releases() {
    let mut l = grapple_lab();
    let y = l.p.pos.y;
    l.input.left = true;
    l.tick();
    assert_eq!(l.p.state, MoveState::Swing, "{:?}", l.log);
    l.run(0.7);
    assert!(l.p.vel.length() > 16.0 && l.p.pos.y > y + 3.0, "{} {}", l.p.pos, l.p.vel);
    l.input.left = false;
    l.run(0.05);
    assert_eq!(l.p.state, MoveState::Air);
    assert!(l.p.hook.is_none());
    // Nothing in range: refused.
    let mut l = grapple_lab();
    l.input.pitch = -0.2;
    l.input.left = true;
    l.tick();
    assert!(l.log.contains(&MoveEvent::HookMissed));
}

#[test]
fn grapple_dash_early_and_high_jump_late() {
    let mut l = grapple_lab();
    let before = l.p.speed();
    l.input.left = true;
    l.run(0.12);
    l.input.jump = true;
    l.tick();
    println!("grapple dash {before:.1} -> {:.1} m/s", l.p.speed());
    assert!(l.did(Trick::GrappleDash));
    assert!(l.p.speed() > before + 6.0);

    // Hook something overhead and ride it for a moment.
    let roof = slab([-20.0, 20.0, -40.0], [20.0, 22.0, 20.0]);
    let mut l = Lab::new(&[runway(60.0), roof], Vec3::new(0.0, 0.05, 0.0));
    wearing(&mut l, LeftGear::Grappler);
    l.input.pitch = 1.3;
    l.input.left = true;
    l.run(0.45);
    l.input.jump = true;
    l.tick();
    println!("grapple high jump {:.1} m/s up", l.p.vel.y);
    assert!(l.did(Trick::GrappleHigh), "{:?}", l.tricks());
    assert!(l.p.vel.y > 13.0);
}

#[test]
fn grapple_feeds_a_wallrun_dash_but_refunds_nothing() {
    let mut l = wallrun_lab(true);
    wearing(&mut l, LeftGear::Grappler);
    l.input.pitch = 0.0;
    // Tag the wall ahead, let go, run it, dash.
    l.input.yaw = -0.5;
    l.input.jump = false;
    l.tap_jump();
    l.run(0.08);
    // The pull carries on upward, but no charge comes back with it.
    (l.p.left_wallrun_used, l.p.wcb_charges) = (true, 0);
    l.input.left = true;
    l.run(0.14);
    l.input.left = false;
    assert!(l.did(Trick::Grapple), "{:?}", l.log);
    assert!(l.p.left_wallrun_used && l.p.wcb_charges == 0);
    l.input.yaw = -0.1;
    l.input.jump = true;
    l.until(1.5, |p| p.state.is_wallrun());
    l.input.yaw = 0.0;
    l.run(0.3);
    l.kick(0.45);
    assert!(l.did(Trick::GrappleWallDash), "{:?}", l.tricks());
}

// --- clamp gauntlet ----------------------------------------------------------------

#[test]
fn clamp_catches_falls_and_descends_slowly() {
    let mut l = air_by_wall(LeftGear::Clamp, Vec3::new(0.0, -40.0, 0.0));
    l.input.left = true;
    l.run(0.5);
    assert_eq!(l.p.state, MoveState::WallSlide);
    assert!((l.p.vel.y + 1.4).abs() < 0.1, "{}", l.p.vel);
    l.input.down = true;
    l.run(0.5);
    assert!((l.p.vel.y + 5.0).abs() < 0.2);
    // Turn away and jump: a normal climb boost.
    l.input.down = false;
    l.kick(PI * 0.5);
    assert!(l.did(Trick::Wcb), "{:?}", l.tricks());
}

#[test]
fn clamping_again_and_again_is_not_a_ladder() {
    let mut l = air_by_wall(LeftGear::Clamp, Vec3::ZERO);
    let start = l.p.pos.y;
    (l.input.yaw, l.input.wish) = (-PI * 0.5, Vec2::Y);
    let mut peak = start;
    for _ in 0..12 {
        // Clamp, press Up to climb, let go of the clamp, clamp again at the top.
        l.input.left = true;
        l.run(0.1);
        l.tap_jump();
        l.input.left = false;
        l.run(0.6);
        peak = peak.max(l.p.pos.y);
    }
    println!("clamping up a wall: {:.1} m", peak - start);
    assert!(peak - start < 6.0, "{}", peak - start);
}

#[test]
fn clamp_climbs_while_falling_and_bare_hands_do_not() {
    let try_climb = |left: LeftGear| {
        let mut l = air_by_wall(left, Vec3::new(0.0, -24.0, 0.0));
        l.input.yaw = -PI * 0.5;
        l.input.wish = Vec2::Y;
        l.input.jump = true;
        l.run(0.2);
        l.did(Trick::WallClimb)
    };
    assert!(try_climb(LeftGear::Clamp));
    assert!(!try_climb(LeftGear::None));
}

// --- back and legs -------------------------------------------------------------------

fn high_up(back: BackGear, vel: Vec3) -> Lab {
    let floor = slab([-900.0, -302.0, -900.0], [900.0, -300.0, 900.0]);
    let mut l = Lab::new(&[floor], Vec3::new(0.0, 0.0, 0.0));
    l.p = PlayerSim::new(Vec3::ZERO, 0.0);
    l.p.vel = vel;
    l.p.loadout.back = back;
    l
}

fn tap_back(l: &mut Lab) {
    l.input.back = true;
    l.tick();
    l.input.back = false;
    l.tick();
}

#[test]
fn glider_covers_ground_and_runs_out() {
    let mut l = high_up(BackGear::Glider, Vec3::new(0.0, -5.0, -11.0));
    tap_back(&mut l);
    assert_eq!(l.p.state, MoveState::Glide);
    l.run(4.0);
    let (dist, drop) = (-l.p.pos.z, -l.p.pos.y);
    println!("glide ratio {:.1}", dist / drop);
    assert!(dist / drop > 3.0, "{dist} m for {drop} m");
    // Diving gains speed.
    let v = l.p.speed();
    l.input.pitch = -0.6;
    l.run(1.0);
    assert!(l.p.speed() > v + 4.0);
    l.input.pitch = 0.0;
    l.until(8.0, |p| p.state != MoveState::Glide);
    tap_back(&mut l);
    assert_ne!(l.p.state, MoveState::Glide, "no charge left in the air");
}

#[test]
fn fall_cancel_takes_a_bounce_and_the_combo() {
    // Straight from a deadly fall: refused.
    let mut l = high_up(BackGear::Glider, Vec3::new(0.0, -36.0, -5.0));
    tap_back(&mut l);
    assert_ne!(l.p.state, MoveState::Glide);
    // With the rail on a wall just before, even a blocked bounce is enough.
    let mut l = air_by_wall(LeftGear::MagRail, Vec3::new(0.0, -36.0, -5.0));
    l.p.loadout.back = BackGear::Glider;
    for _ in 0..3 {
        l.p.flow.add(Trick::LongJump, 1.0);
    }
    tap_left(&mut l);
    tap_back(&mut l);
    assert!(l.did(Trick::FallCancel), "{:?}", l.tricks());
    assert!(l.p.vel.y > -4.0 && l.p.state == MoveState::Glide);
    assert_eq!((l.p.flow.tier, l.p.flow.chain), (0, 1), "the combo is the price");
}

#[test]
fn overdrive_runs_faster_and_hops() {
    let mut l = Lab::full_speed(&[runway(600.0)]);
    l.p.loadout.back = BackGear::Overdrive;
    let before = l.p.speed();
    tap_back(&mut l);
    l.run(1.0);
    assert!(l.p.speed() > before + 2.3, "{}", l.p.speed());
    l.input.jump = true;
    l.tick();
    l.input.jump = false;
    l.until(2.0, |p| p.grounded);
    let v = l.p.speed();
    l.tap_jump();
    assert!(l.did(Trick::StimHop) && l.p.speed() > v + 1.0, "{:?} {v} -> {}", l.tricks(), l.p.speed());
    l.run(4.0);
    tap_back(&mut l);
    assert!(l.log.contains(&MoveEvent::GearDenied), "still cooling down");
}

#[test]
fn shock_boots_take_harder_landings() {
    let drop = |back: BackGear| {
        let course = [slab([-5.0, -5.0, -10.0], [5.0, 8.0, 10.0]), slab([-50.0, -5.0, -200.0], [50.0, 0.0, -10.0])];
        let mut l = Lab::new(&course, Vec3::new(0.0, 8.05, 8.0));
        l.p.loadout.back = back;
        l.forward().until(4.0, |p| !p.grounded);
        l.until(4.0, |p| p.grounded);
        l.run(0.2);
        l.p.health
    };
    assert!(drop(BackGear::None) < 80.0);
    assert_eq!(drop(BackGear::ShockBoots), 100.0);
}

#[test]
fn downshift_slams_down_and_slides_on() {
    let fall = |back: BackGear| {
        let mut l = Lab::full_speed(&[runway(400.0)]);
        l.p.loadout.back = back;
        l.tap_jump();
        l.run(0.35);
        let v = l.p.speed();
        l.input.charge = true;
        l.input.crouch = true;
        l.tick();
        l.input.crouch = false;
        l.input.down = true;
        let vy = l.p.vel.y;
        l.until(2.0, |p| p.grounded);
        l.run(0.05);
        (l, v, vy)
    };
    let (l, v, vy) = fall(BackGear::ShockBoots);
    println!("downshift at {vy:.0} m/s, slide {v:.1} -> {:.1} m/s", l.p.speed());
    assert!(l.did(Trick::Downshift) && !l.did(Trick::Coil));
    assert!((vy + 24.0).abs() < 0.5);
    assert_eq!((l.p.state, l.p.health), (MoveState::Slide, 100.0));
    assert!(l.p.speed() > v + 4.0, "{v} -> {}", l.p.speed());
    // The boots skip the roll and kick harder than bare feet do.
    let (bare, ..) = fall(BackGear::None);
    assert!(bare.did(Trick::Downshift) && bare.p.state == MoveState::Roll && bare.p.speed() < l.p.speed() - 2.0);
}

// --- gloves ------------------------------------------------------------------------------

#[test]
fn every_glove_tier_climbs_runs_and_slides_further() {
    let measure = |g: Glove| {
        let mut c = wall_lab();
        c.p.loadout.glove = g;
        c.until(1.0, |p| p.state == MoveState::WallClimb);
        let y0 = c.p.pos.y;
        let mut climb = 0f32;
        for _ in 0..280 {
            c.tick();
            climb = climb.max(c.p.pos.y - y0);
        }
        let mut w = wallrun_lab(true);
        w.p.loadout.glove = g;
        w.until(1.0, |p| p.state.is_wallrun());
        w.input.yaw = 0.0;
        let run = w.until(6.0, |p| !p.state.is_wallrun());
        let mut s = Lab::full_speed(&[runway(400.0)]);
        s.p.loadout.glove = g;
        s.input.down = true;
        s.tick();
        let z = s.p.pos.z;
        s.until(12.0, |p| p.state != MoveState::Slide);
        (climb, run, z - s.p.pos.z)
    };
    let all: Vec<_> = Glove::ALL.iter().map(|g| (g.name(), measure(*g))).collect();
    for (n, (c, r, s)) in &all {
        println!("{n:<24} climb {c:.2} m   wallrun {r:.2} s   slide {s:.1} m");
    }
    for w in all.windows(2) {
        let (a, b) = (w[0].1, w[1].1);
        assert!(b.0 > a.0 && b.1 > a.1 && b.2 >= a.2 - 0.1, "{} is no better than {}", w[1].0, w[0].0);
    }
    let (wraps, top) = (all[1].1, all[5].1);
    assert!((top.1 / wraps.1 - 1.7).abs() < 0.05);
    assert!((1.4..1.7).contains(&(top.0 / wraps.0)), "climb x{}", top.0 / wraps.0);
}

#[test]
fn respawning_keeps_the_loadout() {
    let mut l = Lab::new(&[runway(50.0)], Vec3::new(0.0, 0.05, 0.0));
    l.p.loadout = Loadout { glove: Glove::Apex, left: LeftGear::Grappler, back: BackGear::Glider, ..Default::default() };
    let worn = l.p.loadout;
    l.p.respawn();
    assert_eq!(l.p.loadout, worn);
}
