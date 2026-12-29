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
fn a_mag_bounce_goes_where_the_view_points() {
    // Running along the wall at 10 m/s, looking along it, up, and away from it.
    let bounce = |yaw: f32, pitch: f32| {
        let mut l = air_by_wall(LeftGear::MagRail, Vec3::new(0.0, -3.0, -10.0));
        (l.input.yaw, l.input.pitch) = (yaw, pitch);
        tap_left(&mut l);
        assert!(l.did(Trick::MagBounce), "{:?}", l.log);
        l
    };
    let (level, up, away) = (bounce(0.0, 0.0), bounce(0.0, 0.8), bounce(PI * 0.5, 0.0));
    println!("mag bounce looking along {:.1}, up {:.1}, away {:.1}", level.p.vel, up.p.vel, away.p.vel);
    // A modest hop off the wall whichever way it points, so that the wall stays in reach.
    assert!((-5.2..-4.0).contains(&level.p.vel.x), "along the wall: a little out from it");
    assert!(up.p.vel.y > level.p.vel.y + 4.0 && up.p.vel.x > level.p.vel.x + 1.0, "up: a climbing arc instead");
    assert!(level.p.vel.z < -9.5 && up.p.vel.z < -9.5, "the run along the wall goes on");
    assert!((-6.8..-5.0).contains(&away.p.vel.x) && away.p.vel.z.abs() < 1.0, "away: straight there, not across the street");
    assert!(level.log.iter().any(|e| matches!(e, MoveEvent::Spark(_))));
    // The arc hangs for a moment without losing pace.
    let mut l = level;
    let before = l.p.speed();
    l.run(0.3);
    assert!(l.p.speed() > before * 0.98 && l.p.vel.y > 3.5, "{}", l.p.vel);
    // And then the rail needs a second and a half.
    l.p.pos.x = 0.7;
    tap_left(&mut l);
    assert_eq!(l.tricks().iter().filter(|t| **t == Trick::MagBounce).count(), 1);
    l.run(1.3);
    (l.p.pos.x, l.p.vel.y) = (0.7, -2.0);
    tap_left(&mut l);
    assert_eq!(l.tricks().iter().filter(|t| **t == Trick::MagBounce).count(), 2);
}

#[test]
fn a_mag_bounce_spins_the_body_once_round_and_away_from_the_wall() {
    let mut l = air_by_wall(LeftGear::MagRail, Vec3::new(0.0, -3.0, -10.0));
    assert_eq!(l.p.spin(), 0.0);
    let before = l.p.outfit(1).active.left;
    tap_left(&mut l);
    assert_ne!(l.p.outfit(1).active.left, before, "others are told");
    // The wall is on the right, so to the left, and never back.
    l.tick();
    let mut last = 0.0;
    let mut t = 0.0;
    while l.p.spin() != 0.0 {
        assert!(l.p.spin() > last, "{} after {last}", l.p.spin());
        last = l.p.spin();
        l.tick();
        t += shared::SIM_DT;
    }
    println!("{:.0} degrees in {t:.2} s", last.to_degrees());
    assert!(last > 350f32.to_radians() && (0.35..0.5).contains(&t));
    assert_eq!(l.input.yaw, l.p.yaw, "the view stays with the player");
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
fn hard_falls_need_down_and_too_hard_ones_a_wallrun() {
    let attempt = |fall: f32, down: bool| {
        let mut l = air_by_wall(LeftGear::MagRail, Vec3::new(0.0, -fall, -9.0));
        l.input.down = down;
        l.tick();
        l.input.down = false;
        l.run(0.05);
        tap_left(&mut l);
        (l.did(Trick::MagBounce), l)
    };
    assert!(attempt(8.0, false).0, "an ordinary fall is nothing");
    assert!(!attempt(22.0, false).0 && attempt(22.0, true).0, "a hard one has to be timed with Down");
    assert!(attempt(28.0, true).0);
    assert!(!attempt(33.0, true).0, "past 31.5 m/s the coils give up");
    // Unless a wallrun comes straight after: up to twice the height that kills.
    let wall = slab([1.6, -60.0, -90.0], [6.0, 90.0, 90.0]);
    let cancel = |fall: f32, wait: f32| {
        let mut l = midair(&[wall], Vec3::new(0.8, 40.0, 0.0), Vec3::new(0.0, -fall, -9.0));
        wearing(&mut l, LeftGear::MagRail);
        tap_left(&mut l);
        assert!(!l.did(Trick::MagBounce));
        l.run(wait);
        (l.input.wish, l.input.yaw, l.input.jump) = (Vec2::Y, -0.1, true);
        l.run(0.1);
        l
    };
    let l = cancel(36.0, 0.0);
    assert!(l.did(Trick::MagFallCancel) && l.p.state.is_wallrun() && l.p.vel.y > -2.0, "{:?} {}", l.tricks(), l.p.vel);
    assert!(!cancel(36.0, 0.6).did(Trick::MagFallCancel), "too late");
    assert!(!cancel(47.0, 0.0).did(Trick::MagFallCancel), "nothing helps against this");
    let bare = {
        let mut l = midair(&[wall], Vec3::new(0.8, 40.0, 0.0), Vec3::new(0.0, -36.0, -9.0));
        (l.input.wish, l.input.yaw, l.input.jump) = (Vec2::Y, -0.1, true);
        l.run(0.15);
        l
    };
    assert!(!bare.p.state.is_wallrun(), "bare hands never catch that");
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
    assert!((21.0..=28.0).contains(&l.p.speed()) && l.p.vel.y < 5.0, "{}", l.p.vel);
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
    // Up, and near enough to the wall to turn straight back to it.
    assert!((5.5..7.5).contains(&l.p.speed()) && l.p.vel.y > 8.5, "{}", l.p.vel);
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
fn a_rail_runs_dead_level_on_either_side() {
    let drop = |right: bool, left: LeftGear| {
        let mut l = wallrun_lab(right);
        wearing(&mut l, left);
        l.until(1.0, |p| p.state.is_wallrun());
        let y = l.p.pos.y;
        l.input.yaw = 0.0;
        l.run(1.3);
        l.p.pos.y - y
    };
    for right in [false, true] {
        let (bare, rail) = (drop(right, LeftGear::None), drop(right, LeftGear::MagRail));
        println!("height over 1.3 s of wall: bare {bare:.2} m, rail {rail:.3} m");
        assert!((-2.0..-1.0).contains(&bare) && rail.abs() < 0.01);
    }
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
    // Off the wall, but only a step.
    assert!(l.did(Trick::MagDash) && (1.0..3.0).contains(&l.p.vel.x), "{:?} {}", l.tricks(), l.p.vel);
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
    l.vaults = true;
    l.until(3.0, |p| p.state == MoveState::Vault);
    assert!(l.did(Trick::MagVaultDash), "{:?}", l.tricks());
    assert!(l.p.speed() > 13.0, "{}", l.p.speed());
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
    // Without one a run at it carries a good way up, and then back down.
    let bare = ride(LeftGear::None);
    assert!(bare.p.pos.y < 6.5 && bare.p.pos.z > -40.0 && bare.p.pos.z > up.p.pos.z + 15.0, "no rail, no ride to the top: {}", bare.p.pos);
}

// --- winch grappler --------------------------------------------------------------

fn grapple_lab() -> Lab {
    let beam = slab([-4.0, 6.0, -23.0], [4.0, 18.0, -17.0]);
    let course = [slab([-5.0, -2.0, -8.0], [5.0, 0.0, 10.0]), beam, slab([-50.0, -42.0, -200.0], [50.0, -40.0, 50.0])];
    let mut l = Lab::new(&course, Vec3::new(0.0, 0.05, 6.0));
    wearing(&mut l, LeftGear::Grappler);
    l.forward().until(3.0, |p| p.pos.z < -7.0);
    l.tap_jump();
    l.input.pitch = 0.62;
    l.run(0.15);
    // Off the edge it goes further than this lab is long.
    (l.p.vel.x, l.p.vel.z) = (0.0, -9.0);
    l
}

#[test]
fn the_winch_yanks_in_a_straight_line_and_never_swings() {
    let mut l = grapple_lab();
    l.input.left = true;
    l.tick();
    assert_eq!(l.p.state, MoveState::Swing, "{:?}", l.log);
    let anchor = l.p.hook.unwrap().anchor;
    // It leans into it, and from then on stays on the line.
    let first = l.p.vel.length();
    l.run(0.1);
    assert!(l.p.vel.length() < 14.0, "an instant warp: {first} -> {}", l.p.vel);
    l.run(0.35);
    let (from, body) = (l.p.pos, Vec3::Y * 1.2);
    let line = (anchor - from - body).normalize();
    let mut worst = 0f32;
    let mut t = 0.0;
    while l.p.state == MoveState::Swing {
        assert!(l.p.vel.normalize().dot(line) > 0.98, "not toward the hook: {} against {line}", l.p.vel);
        assert!((12.0..14.5).contains(&l.p.vel.length()), "a steady haul: {}", l.p.vel);
        worst = worst.max((l.p.pos - from).reject_from(line).length());
        l.tick();
        t += shared::SIM_DT;
        assert!(t < 1.5, "it has to let go by itself");
    }
    println!("yanked {:.1} m in {t:.2} s, {:.0} mm off the line", (l.p.pos - from).length(), worst * 1000.0);
    assert!(worst < 0.15, "that is an arc: {worst}");
    assert!((11.5..16.0).contains(&l.p.vel.length()) && l.p.hook.is_none(), "it lets go at the speed it pulled");
    // Nothing anywhere near the aim: refused.
    let mut l = grapple_lab();
    l.input.pitch = 0.9;
    l.input.yaw = PI * 0.5;
    l.input.left = true;
    l.tick();
    assert!(l.log.contains(&MoveEvent::HookMissed), "{:?}", l.log);
}

#[test]
fn the_hook_finds_what_was_nearly_aimed_at() {
    // Off the edge of the beam by a few degrees, and by too many.
    let fire = |yaw: f32, pitch: f32, features: Features| {
        let mut l = grapple_lab();
        l.features = features;
        (l.input.yaw, l.input.pitch) = (yaw, pitch);
        l.input.left = true;
        l.tick();
        l
    };
    let edge = (4.0f32 / 8.4).atan();
    assert!(fire(edge + 0.06, 0.55, Features::default()).p.hook.is_some(), "a near miss counts");
    assert!(fire(edge + 0.35, 0.55, Features::default()).p.hook.is_none(), "a wild one does not");
    // A cable out to the side, thinner than anything one could hit.
    let zip = Zipline { a: Vec3::new(-10.0, 6.0, -30.0), b: Vec3::new(-10.0, 3.2, 30.0) };
    let l = fire(PI * 0.5 - 0.35, 0.24, Features::new(vec![], vec![], vec![zip]));
    let hook = l.p.hook.expect("cables count too").anchor;
    assert!((hook.x + 10.0).abs() < 0.1, "{hook}");
    // Speed stretches the reach.
    let reach = |speed: f32| {
        let wall = slab([-60.0, -60.0, -26.0], [60.0, 60.0, -20.0]);
        let mut l = midair(&[wall], Vec3::ZERO, Vec3::NEG_Z * speed);
        wearing(&mut l, LeftGear::Grappler);
        l.p.aim_hook(&l.world, &l.features, &l.tune).is_some()
    };
    assert!(!reach(5.0) && reach(20.0));
}

/// High over nothing but one long wall ahead, close enough to hook again and again.
fn open_shaft(vel: Vec3) -> Lab {
    let wall = slab([-60.0, -90.0, -14.0], [60.0, 90.0, -10.0]);
    let mut l = midair(&[wall], Vec3::ZERO, vel);
    wearing(&mut l, LeftGear::Grappler);
    l
}

fn shoot(l: &mut Lab) -> bool {
    l.run(0.8);
    let shots = |l: &Lab| l.tricks().iter().filter(|t| **t == Trick::Grapple).count();
    let before = shots(l);
    l.input.left = true;
    l.run(0.05);
    l.input.left = false;
    l.run(0.1);
    shots(l) > before
}

#[test]
fn the_winch_has_one_shot_in_the_air() {
    let mut l = open_shaft(Vec3::new(0.0, 6.0, 0.0));
    assert_eq!(l.p.grapple_air_ammo, 1);
    assert!(shoot(&mut l));
    assert_eq!(l.p.grapple_air_ammo, 0);
    // The wall is still right there, and it stays refused however often it is tried.
    for _ in 0..3 {
        l.p.pos = Vec3::new(0.0, 200.0, 0.0);
        l.p.vel = Vec3::ZERO;
        assert!(!shoot(&mut l));
        assert!(l.log.contains(&MoveEvent::Denied(Denied::Grapple)));
    }
}

#[test]
fn only_ground_pads_cables_and_resets_reload_the_winch() {
    let empty = |f: Features, solids: &[Solid], pos: Vec3, vel: Vec3| {
        let mut l = midair(solids, pos, vel);
        l.features = f;
        wearing(&mut l, LeftGear::Grappler);
        l.p.grapple_air_ammo = 0;
        l
    };
    let up = Vec3::Y * 200.0;
    let floor = [slab([-20.0, -2.0, -20.0], [20.0, 0.0, 20.0])];
    let mut l = empty(Features::default(), &floor, Vec3::Y * 1.0, Vec3::ZERO);
    l.until(2.0, |p| p.grounded);
    l.tick();
    assert_eq!(l.p.grapple_air_ammo, 1, "ground");
    let pad = Pad { pos: up, radius: 1.5, launch: Vec3::Y * 15.0 };
    let mut l = empty(Features::new(vec![pad], vec![], vec![]), &floor, Vec3::Y * 1.0, Vec3::ZERO);
    l.until(2.0, |p| p.vel.y > 5.0);
    assert_eq!(l.p.grapple_air_ammo, 1, "a pad");
    let zip = Zipline { a: up + Vec3::new(0.0, 2.2, 5.0), b: up + Vec3::new(0.0, 0.2, -40.0) };
    let mut l = empty(Features::new(vec![], vec![], vec![zip]), &[], Vec3::ZERO, Vec3::new(0.0, 0.0, -6.0));
    l.until(1.0, |p| p.state == MoveState::Zipline);
    assert_eq!(l.p.grapple_air_ammo, 1, "a cable");
    let mut l = empty(Features::default(), &[], Vec3::ZERO, Vec3::ZERO);
    l.p.loadout.back = BackGear::Resetter;
    tap_back(&mut l);
    assert_eq!(l.p.grapple_air_ammo, 1, "the resetter");
    // A stim pulled at the last moment does it, one pulled early does not.
    for (used, left) in [(0.96, 1), (0.5, 0)] {
        let mut l = empty(Features::default(), &[], Vec3::ZERO, Vec3::ZERO);
        l.p.loadout.back = BackGear::Overdrive;
        tap_back(&mut l);
        l.p.overdrive = l.tune.overdrive_time * (1.0 - used);
        tap_back(&mut l);
        assert_eq!((l.p.overdrive, l.p.grapple_air_ammo), (0.0, left), "stim pulled at {used}");
    }
    // Walls and wallruns do nothing for it.
    let wall = slab([1.6, -90.0, -90.0], [6.0, 90.0, 90.0]);
    let mut l = empty(Features::default(), &[wall], Vec3::X * 0.9, Vec3::new(0.0, 1.0, -11.0));
    assert!(reach_for(&mut l, 1.0, 0.0, 0.4));
    l.run(0.3);
    assert_eq!(l.p.grapple_air_ammo, 0);
}

#[test]
fn a_shot_from_the_ground_is_free() {
    let roof = slab([-20.0, 9.0, -40.0], [20.0, 11.0, 20.0]);
    let mut l = Lab::new(&[runway(60.0), roof], Vec3::new(0.0, 0.05, 0.0));
    wearing(&mut l, LeftGear::Grappler);
    l.input.pitch = 1.3;
    l.input.left = true;
    l.run(0.22);
    l.input.jump = true;
    l.tick();
    (l.input.jump, l.input.left) = (false, false);
    assert!(l.did(Trick::GrappleHigh) && !l.p.grounded);
    assert_eq!(l.p.grapple_air_ammo, 1, "the high jump leaves the midair shot");
}

#[test]
fn crouch_reels_slowly_and_down_leaves_in_a_coil() {
    let mut l = open_shaft(Vec3::ZERO);
    (l.input.left, l.input.crouch) = (true, true);
    l.run(0.5);
    assert!(l.p.state == MoveState::Swing && l.p.vel.length() < 7.0, "a crawl: {}", l.p.vel);
    let mut l = open_shaft(Vec3::ZERO);
    l.input.left = true;
    l.run(0.15);
    (l.input.left, l.input.down) = (false, true);
    l.tick();
    l.input.left = true;
    l.run(0.05);
    assert!(l.did(Trick::GrappleCoil) && l.p.state == MoveState::Coil && l.p.speed() > 9.0, "{:?} {}", l.tricks(), l.p.vel);
}

#[test]
fn a_grapple_gives_a_slide_its_kick_back() {
    let slide_twice = |hook: bool| {
        let beam = slab([-30.0, 2.0, -45.0], [30.0, 6.0, -40.0]);
        let mut l = Lab::full_speed(&[runway(200.0), beam]);
        wearing(&mut l, LeftGear::Grappler);
        l.until(5.0, |p| p.pos.z < -29.0);
        l.input.down = true;
        l.run(0.15);
        if hook {
            (l.input.left, l.input.pitch) = (true, 0.17);
            l.run(0.10);
            // Tapped again, it lets go.
            l.input.left = false;
            l.tick();
            l.input.left = true;
            l.tick();
        }
        (l.input.left, l.input.down) = (false, false);
        l.until(0.7, |p| p.grounded && p.state == MoveState::Run);
        l.input.down = true;
        l.run(0.05);
        l.tricks().iter().filter(|t| **t == Trick::Slide).count()
    };
    assert_eq!((slide_twice(false), slide_twice(true)), (1, 2));
}

#[test]
fn a_grapple_and_a_wallrun_cancel_a_deadly_fall() {
    let wall = slab([1.6, -60.0, -90.0], [6.0, 60.0, 90.0]);
    let fall = |hook: bool| {
        let mut l = midair(&[wall], Vec3::new(0.6, 30.0, 0.0), Vec3::new(0.0, -34.0, -9.0));
        wearing(&mut l, LeftGear::Grappler);
        l.input.wish = Vec2::Y;
        if hook {
            // A little down and ahead, onto the same wall.
            (l.input.yaw, l.input.pitch) = (-0.12, -0.25);
            l.input.left = true;
            l.run(0.14);
            l.input.left = false;
        }
        (l.input.yaw, l.input.pitch, l.input.jump) = (-0.1, 0.0, true);
        l.run(0.15);
        l
    };
    let l = fall(true);
    assert!(l.did(Trick::GrappleCancel) && l.p.state.is_wallrun() && l.p.vel.y > -2.0, "{:?} {}", l.tricks(), l.p.vel);
    assert!(!fall(false).p.state.is_wallrun());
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
    assert!((20.0..=29.0).contains(&l.p.speed()), "{before} -> {}", l.p.speed());

    // Hook something overhead and ride it for a moment.
    let roof = slab([-20.0, 9.0, -40.0], [20.0, 11.0, 20.0]);
    let mut l = Lab::new(&[runway(60.0), roof], Vec3::new(0.0, 0.05, 0.0));
    wearing(&mut l, LeftGear::Grappler);
    l.input.pitch = 1.3;
    l.input.left = true;
    l.run(0.22);
    l.input.jump = true;
    l.tick();
    println!("grapple high jump {:.1} m/s up", l.p.vel.y);
    assert!(l.did(Trick::GrappleHigh), "{:?}", l.tricks());
    assert!((13.0..21.0).contains(&l.p.vel.y));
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

/// On the right-hand wall with the clamp on, looking up or down by `pitch`.
fn grip_run(pitch: f32, secs: f32, left: LeftGear) -> (Lab, f32) {
    let wall = slab([1.6, -60.0, -90.0], [6.0, 60.0, 90.0]);
    let mut l = midair(&[wall], Vec3::new(0.8, 0.0, 0.0), Vec3::new(0.0, 2.0, -10.7));
    wearing(&mut l, left);
    assert!(reach_for(&mut l, 1.0, 0.0, 0.4));
    let y = l.p.pos.y;
    l.input.pitch = pitch;
    l.run(secs);
    let rise = l.p.pos.y - y;
    (l, rise)
}

#[test]
fn the_clamp_runs_up_and_down_walls() {
    let rise = |pitch: f32| grip_run(pitch, 1.2, LeftGear::Clamp).1;
    let all: Vec<f32> = [-1.2, -0.5, 0.0, 0.5, 1.2].map(rise).to_vec();
    println!("1.2 s of wallrun looking down hard, down, level, up, up hard: {all:.1?} m");
    assert!(all.windows(2).all(|w| w[1] > w[0] + 0.8), "smooth and in order: {all:.1?}");
    assert!(all[0] < -7.0 && all[4] > 5.5 && all[2].abs() < 1.2);
    // Without the clamp the view changes nothing.
    let bare = |p: f32| grip_run(p, 0.8, LeftGear::None).1;
    assert!((bare(1.2) - bare(-1.2)).abs() < 1e-3);
    // Going up costs pace only while going up: a dash at >= 13.5 m/s still has all of it.
    let wall = slab([1.6, -60.0, -90.0], [6.0, 60.0, 90.0]);
    let mut l = midair(&[wall], Vec3::new(0.8, 0.0, 0.0), Vec3::new(0.0, 2.0, -14.2));
    wearing(&mut l, LeftGear::Clamp);
    assert!(reach_for(&mut l, 1.0, 0.0, 0.4));
    l.input.pitch = 1.2;
    l.run(0.2);
    assert!(l.p.speed() < 9.5, "{}", l.p.speed());
    l.input.pitch = 0.0;
    l.tap_jump();
    assert!(l.did(Trick::WallrunDash) && l.p.speed() > 16.0, "{:?} {}", l.tricks(), l.p.speed());
}

#[test]
fn the_clamps_climbing_hold_switches_off_and_on() {
    let (mut l, _) = grip_run(0.0, 0.1, LeftGear::Clamp);
    assert!(l.p.powergrip, "on to begin with");
    tap_left(&mut l);
    assert!(!l.p.powergrip && l.p.state.is_wallrun() && l.log.contains(&MoveEvent::Powergrip(false)));
    let y = l.p.pos.y;
    l.input.pitch = 1.2;
    l.run(0.8);
    assert!(l.p.pos.y < y + 2.0, "it is an ordinary run now");
    tap_left(&mut l);
    assert!(l.p.powergrip);
}

#[test]
fn the_clamp_runs_over_the_top_of_a_wall() {
    // A wall whose top is a few metres up.
    let wall = slab([1.6, -60.0, -90.0], [9.0, 5.0, 90.0]);
    let mut l = midair(&[wall], Vec3::new(0.8, 0.0, 0.0), Vec3::new(0.0, 2.0, -10.7));
    wearing(&mut l, LeftGear::Clamp);
    assert!(reach_for(&mut l, 1.0, 0.0, 0.4));
    l.input.pitch = 1.2;
    l.until(1.9, |p| p.grounded);
    assert!((l.p.pos.y - 205.0).abs() < 0.2, "{}", l.p.pos);
}

#[test]
fn the_clamp_slows_and_stretches_a_dropdown() {
    let drop = |left: LeftGear| {
        let mut l = Lab::new(&[slab([-14.0, -100.0, -80.0], [0.0, 20.0, 80.0])], Vec3::new(-0.6, 20.05, 0.0));
        wearing(&mut l, left);
        l.input.down = true;
        l.tick();
        l.input.down = false;
        l.run(0.6);
        (20.0 - l.p.pos.y, 0.6 + l.until(4.0, |p| p.state != MoveState::Dropdown))
    };
    let (bare, clamp) = (drop(LeftGear::None), drop(LeftGear::Clamp));
    println!("dropdown after 0.6 s: {:.1} m, clamp {:.1} m; lasts {:.2} and {:.2} s", bare.0, clamp.0, bare.1, clamp.1);
    assert!(clamp.0 < bare.0 - 0.6 && clamp.1 > bare.1 * 1.7);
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
fn fall_cancel_takes_a_bounce_and_keeps_the_combo() {
    // Straight from a deadly fall: refused.
    let mut l = high_up(BackGear::Glider, Vec3::new(0.0, -36.0, -5.0));
    tap_back(&mut l);
    assert_ne!(l.p.state, MoveState::Glide);
    // With the rail on a wall just before, even a blocked bounce is enough.
    let mut l = air_by_wall(LeftGear::MagRail, Vec3::new(0.0, -36.0, -5.0));
    l.p.loadout.back = BackGear::Glider;
    for _ in 0..3 {
        l.p.flow.add(Trick::LongJump);
    }
    tap_left(&mut l);
    tap_back(&mut l);
    assert!(l.did(Trick::FallCancel), "{:?}", l.tricks());
    assert!(l.p.vel.y > -4.0 && l.p.state == MoveState::Glide);
    assert!(l.p.flow.chain == 4, "the combo goes on: {:?}", l.p.flow);
    // So it does through an ordinary opening, and the flight itself.
    let mut l = high_up(BackGear::Glider, Vec3::new(0.0, -5.0, -11.0));
    for _ in 0..3 {
        l.p.flow.add(Trick::LongJump);
    }
    let before = l.p.flow.chain;
    tap_back(&mut l);
    l.run(6.0);
    assert!(l.p.state == MoveState::Glide && l.p.flow.chain == before + 1, "{:?}", l.p.flow);
}

/// Running with the stim in for `secs`.
fn stimmed(secs: f32) -> Lab {
    // A long way, in pieces no bigger than the city's.
    let floor: Vec<Solid> = (0..12).map(|k| slab([-30.0, -2.0, -40.0 * (k + 1) as f32], [30.0, 0.0, 10.0 - 40.0 * k as f32])).collect();
    let mut l = Lab::full_speed(&floor);
    l.p.loadout.back = BackGear::Overdrive;
    tap_back(&mut l);
    assert!(l.log.contains(&MoveEvent::StimIn) && l.p.overdrive > 14.0);
    l.run(secs);
    l
}

#[test]
fn the_stim_stays_in_until_it_is_pulled() {
    let mut l = stimmed(0.0);
    let base = l.tune.run_speed;
    // A third faster within a few steps, and for as long as it is in.
    l.run(0.4);
    assert!((l.p.speed() / base - 1.3).abs() < 0.02, "{}", l.p.speed());
    l.run(11.6);
    assert!(l.p.overdrive > 0.0 && (l.p.speed() / base - 1.3).abs() < 0.02, "still in after twelve seconds");
    tap_back(&mut l);
    assert!(l.p.overdrive == 0.0);
    l.run(3.0);
    assert!(l.p.speed() < base + 0.3);
}

#[test]
fn pulling_the_stim_late_is_the_reward_and_too_late_kills() {
    let wait = |secs: f32| {
        let mut l = stimmed(secs);
        l.log.clear();
        tap_back(&mut l);
        let w = l.log.iter().find_map(|e| if let MoveEvent::StimOut(w) = e { Some(*w) } else { None });
        (w.expect("it did not come out"), l.did(Trick::StimReset), l)
    };
    let waits: Vec<f32> = [0.2, 4.0, 8.0, 12.0].iter().map(|s| wait(*s).0).collect();
    println!("pulled after 0.2, 4, 8, 12 s: ready again in {waits:.1?} s");
    assert!(waits.windows(2).all(|w| w[1] < w[0] - 4.0) && waits[0] > 25.0 && waits[3] < 10.0);
    let (perfect, reset, mut l) = wait(14.2);
    assert!(reset && perfect < 3.0, "the last second is a reset: {perfect}");
    // Not before the wait is over, then again.
    tap_back(&mut l);
    assert!(l.p.overdrive == 0.0 && l.log.contains(&MoveEvent::GearDenied));
    l.run(perfect);
    tap_back(&mut l);
    assert!(l.p.overdrive > 0.0);
    // Left in: dead, and back on the last safe roof with it out.
    let mut l = stimmed(15.1);
    assert!(l.log.contains(&MoveEvent::Overdose) && l.p.state == MoveState::Dead);
    l.run(1.5);
    assert!(l.log.contains(&MoveEvent::Respawned) && l.p.overdrive == 0.0 && l.p.health == 100.0);
}

#[test]
fn the_stim_takes_most_of_a_fall_and_none_of_a_deadly_one() {
    let fall = |height: f32, stim: bool| {
        let course = [slab([-5.0, -5.0, -10.0], [5.0, height, 10.0]), slab([-50.0, -5.0, -200.0], [50.0, 0.0, -10.0])];
        let mut l = Lab::new(&course, Vec3::new(0.0, height + 0.05, 8.0));
        l.p.loadout.back = BackGear::Overdrive;
        if stim {
            tap_back(&mut l);
        }
        l.forward().until(4.0, |p| !p.grounded);
        l.until(6.0, |p| p.grounded);
        l.until(1.0, |p| p.health < 100.0);
        l.p.health
    };
    let (plain, soft) = (fall(24.0, false), fall(24.0, true));
    println!("24 m without a roll: {plain:.0} health left, {soft:.0} with the stim");
    assert!(((100.0 - soft) / (100.0 - plain) - 0.25).abs() < 0.06);
    assert!(fall(36.0, true) <= 0.0, "it does not save anyone from a deadly fall");
}

#[test]
fn tossing_the_stim_into_a_jump_hops() {
    let hop = |gap: f32| {
        let mut l = stimmed(1.0);
        tap_back(&mut l);
        l.run(gap);
        let v = l.p.speed();
        l.tap_jump();
        (l.did(Trick::StimHop), l.p.speed() - v, l.p.vel.y)
    };
    let (did, gain, vy) = hop(0.05);
    println!("stim hop: +{gain:.1} m/s, {vy:.1} up");
    assert!(did && gain > 2.5 && vy > 9.0);
    assert!(!hop(0.4).0);
}

#[test]
fn impact_boots_take_nine_metres_off_a_fall() {
    let survives = |height: f32, leg: LegGear| {
        let course = [slab([-5.0, -5.0, -10.0], [5.0, height, 10.0]), slab([-50.0, -5.0, -200.0], [50.0, 0.0, -10.0])];
        let mut l = Lab::new(&course, Vec3::new(0.0, height + 0.05, 8.0));
        l.p.loadout.leg = leg;
        l.forward().until(4.0, |p| !p.grounded);
        l.until(6.0, |p| p.grounded || p.state == MoveState::Dead);
        l.run(0.2);
        l.p.health == 100.0
    };
    let limit = |leg: LegGear| (20..300).map(|d| d as f32 * 0.1).take_while(|h| survives(*h, leg)).last().unwrap();
    let (bare, boots) = (limit(LegGear::None), limit(LegGear::Impact));
    println!("unhurt from {bare:.1} m, in boots from {boots:.1} m");
    assert!((boots - bare - 9.0).abs() < 0.3);
}

#[test]
fn downshift_slams_down_and_slides_on() {
    let fall = |leg: LegGear| {
        let mut l = Lab::full_speed(&[runway(400.0)]);
        l.p.loadout.leg = leg;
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
    let (l, v, vy) = fall(LegGear::Impact);
    println!("downshift at {vy:.0} m/s, slide {v:.1} -> {:.1} m/s", l.p.speed());
    assert!(l.did(Trick::Downshift) && !l.did(Trick::Coil));
    assert!((vy + 24.0).abs() < 0.5);
    assert_eq!((l.p.state, l.p.health), (MoveState::Slide, 100.0));
    assert!(l.p.speed() > v + 4.0, "{v} -> {}", l.p.speed());
    // The boots skip the roll and kick harder than bare feet do.
    let (bare, ..) = fall(LegGear::None);
    assert!(bare.did(Trick::Downshift) && bare.p.state == MoveState::Roll && bare.p.speed() < l.p.speed() - 2.0);
    // And they have a key of their own for it.
    let mut l = high_up(BackGear::None, Vec3::new(0.0, 0.0, -9.0));
    l.p.loadout.leg = LegGear::Impact;
    l.run(0.1);
    l.input.leg = true;
    l.tick();
    assert!(l.did(Trick::Downshift));
}

// --- gloves ------------------------------------------------------------------------------

#[test]
fn every_glove_tier_climbs_and_runs_further() {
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
        (climb, run)
    };
    let all: Vec<_> = Glove::ALL[..14].iter().map(|g| (*g, measure(*g))).collect();
    for (g, (c, r)) in &all {
        println!("{:<18} climb {c:.2} m   wallrun {r:.2} s", g.name());
    }
    for w in all.windows(2) {
        let (a, b) = (w[0].1, w[1].1);
        let same = w[0].0.power(1) == w[1].0.power(1);
        assert!(if same { a == b } else { b.0 > a.0 && b.1 > a.1 }, "{} against {}", w[1].0.name(), w[0].0.name());
    }
    let (base, top) = (all[1].1, all[13].1);
    assert!((top.1 / base.1 - 1.78).abs() < 0.05, "wallrun x{}", top.1 / base.1);
    assert!((1.7..1.9).contains(&(top.0 / base.0)), "climb x{}", top.0 / base.0);
}

#[test]
fn respawning_keeps_the_loadout() {
    let mut l = Lab::new(&[runway(50.0)], Vec3::new(0.0, 0.05, 0.0));
    l.p.loadout = Loadout { glove: Glove::Twin, left: LeftGear::Grappler, back: BackGear::Glider, leg: LegGear::Phase, ..Default::default() };
    let worn = l.p.loadout;
    l.p.respawn();
    assert_eq!(l.p.loadout, worn);
}
