//! What goes on the arms: glove tiers with something special, the tools worn in their
//! place, ropes to anchor spots, the ice axe and the redirector.

mod common;
use common::*;
use shared::glam::{Vec2, Vec3};
use shared::loadout::*;
use shared::movement::*;
use shared::world::*;
use std::f32::consts::PI;

const UP: f32 = 200.0;

fn tap(l: &mut Lab, key: fn(&mut MoveInput) -> &mut bool) {
    *key(&mut l.input) = true;
    l.tick();
    *key(&mut l.input) = false;
    l.tick();
}
fn right(i: &mut MoveInput) -> &mut bool {
    &mut i.right
}
fn left(i: &mut MoveInput) -> &mut bool {
    &mut i.left
}

// --- right arm -------------------------------------------------------------------

/// Boosts in a row off one wall, hands-free, until one is refused.
fn boosts(glove: Glove) -> usize {
    let wall = slab([-60.0, -60.0, -14.0], [60.0, 90.0, -10.0]);
    let mut l = midair(&[wall], Vec3::new(0.0, 0.0, -9.5), Vec3::new(0.0, 5.0, -1.0));
    l.p.loadout.glove = glove;
    // Charges are counted from the ground up.
    l.p.respawn();
    l.p.pos = Vec3::new(0.0, UP, -9.55);
    l.p.vel = Vec3::Y * 6.0;
    for _ in 0..5 {
        (l.input.yaw, l.input.pitch, l.input.jump) = (0.0, 0.9, true);
        for _ in 0..60 {
            l.tick();
            if l.p.state == MoveState::WallClimb {
                break;
            }
        }
        if l.p.state != MoveState::WallClimb {
            break;
        }
        l.input.jump = false;
        l.run(0.05);
        l.input.yaw = PI;
        l.tap_jump();
    }
    l.log.iter().filter(|e| matches!(e, MoveEvent::Boost(_))).count()
}

#[test]
fn the_mastery_glove_has_a_third_climb_boost_in_it() {
    assert_eq!((boosts(Glove::Runner), boosts(Glove::Radiant), boosts(Glove::Mastery)), (2, 2, 3));
}

#[test]
fn the_adaptive_glove_grows_with_its_owner() {
    let power = |level: u32| {
        let mut l = midair(&[], Vec3::ZERO, Vec3::ZERO);
        l.p.loadout.glove = Glove::Adaptive;
        l.p.level = level;
        l.tick();
        l.p.powers()
    };
    let all: Vec<_> = (1..=60).map(power).collect();
    assert!(all.windows(2).all(|w| w[1].climb > w[0].climb && w[1].wallrun > w[0].wallrun));
    let perks = |g: Glove| Loadout { glove: g, ..Default::default() }.perks(1);
    assert!((all[0].climb - perks(Glove::Bare).climb).abs() < 1e-4 && (all[59].climb - perks(Glove::Radiant).climb).abs() < 1e-4);
}

/// Runs along the wall on the right, kicks off, and leans back to the same wall.
fn same_side_runs(glove: Glove) -> usize {
    let wall = slab([1.6, -90.0, -400.0], [6.0, 90.0, 90.0]);
    let mut l = midair(&[wall], Vec3::new(0.8, 0.0, 0.0), Vec3::new(0.0, 4.0, -12.0));
    l.p.loadout.glove = glove;
    l.p.respawn();
    l.p.pos = Vec3::new(0.8, UP, 0.0);
    l.p.vel = Vec3::new(0.0, 4.0, -12.0);
    l.log.clear();
    for _ in 0..4 {
        // Never a turn round: forward and right, until the hand is on it.
        (l.input.wish, l.input.yaw, l.input.jump) = (Vec2::ONE, -0.25, true);
        for _ in 0..180 {
            l.tick();
            if l.p.state.is_wallrun() {
                break;
            }
        }
        if !l.p.state.is_wallrun() {
            break;
        }
        assert_eq!(l.p.state, MoveState::WallrunR);
        (l.input.wish, l.input.yaw, l.input.jump) = (Vec2::Y, 0.0, false);
        // Long enough that the exit is a plain hop off, and always looking ahead.
        l.run(0.5);
        l.tap_jump();
        l.run(0.12);
    }
    l.tricks().iter().filter(|t| matches!(t, Trick::Wallrun | Trick::DoubleWallrun)).count()
}

#[test]
fn the_cyber_arm_runs_twice_on_the_same_side() {
    assert_eq!((same_side_runs(Glove::Runner), same_side_runs(Glove::CyberArm)), (1, 2));
}

/// Falls onto a rail at `vy` with `speed` forward and lets the hands do the rest.
fn fall_onto_rail(glove: Glove, vy: f32, press: Option<f32>) -> Lab {
    let rail = slab([-3.0, 0.0, -3.4], [3.0, 1.0, -3.0]);
    let floor = slab([-30.0, -2.0, -90.0], [30.0, 0.0, 6.0]);
    let speed = 9.0;
    // Just above the top of the rail when it gets there.
    let t = 2.55 / speed;
    let mut l = midair(&[rail, floor], Vec3::new(0.0, 0.35 + vy * t + 11.5 * t * t, 0.0), Vec3::new(0.0, -vy, -speed));
    l.p.loadout.glove = glove;
    l.p.vault_mode = VaultMode::Speed;
    l.input.wish = if press.is_some() { Vec2::ZERO } else { Vec2::Y };
    if let Some(early) = press {
        l.run((t - early).max(0.0));
        l.tap_jump();
    }
    l.vaults = press.is_none();
    for _ in 0..90 {
        l.tick();
        if l.p.state == MoveState::Vault {
            break;
        }
    }
    l
}

#[test]
fn the_vault_hook_springs_a_fall_forward() {
    let plain = fall_onto_rail(Glove::Runner, 12.0, None);
    let hook = fall_onto_rail(Glove::VaultHook, 12.0, None);
    println!("falling at 12 onto a rail: {:.1} m/s without the hook, {:.1} with it", plain.p.speed(), hook.p.speed());
    assert!(hook.did(Trick::SpringVault) && !plain.did(Trick::SpringVault), "{:?}", hook.tricks());
    // 1.7 times the falling speed on top of the nine it came with.
    assert!(hook.p.speed() > 9.0 + 1.7 * 12.0 && plain.p.speed() < 14.0);
    // Running into one on the level there is nothing to convert.
    let mut l = Lab::full_speed(&[runway(200.0), slab([-3.0, 0.0, -30.4], [3.0, 1.0, -30.0])]);
    l.p.loadout.glove = Glove::VaultHook;
    l.vaults = true;
    l.until(6.0, |p| p.state == MoveState::Vault);
    assert!(!l.did(Trick::SpringVault) && l.p.speed() < 16.0);
}

#[test]
fn the_vault_hook_takes_an_early_press_and_a_longer_reach() {
    // Up pressed well before the rail, with no direction held at all.
    for early in [0.1, 0.25] {
        assert_eq!(fall_onto_rail(Glove::VaultHook, 3.0, Some(early)).p.state, MoveState::Vault, "{early} s early");
    }
    assert_ne!(fall_onto_rail(Glove::Runner, 3.0, Some(0.25)).p.state, MoveState::Vault);
    // The hands are on it from further away.
    let reach = |glove: Glove| {
        let mut l = Lab::full_speed(&[runway(200.0), slab([-3.0, 0.0, -31.0], [3.0, 1.0, -30.0])]);
        l.p.loadout.glove = glove;
        l.vaults = true;
        l.until(6.0, |p| p.state == MoveState::Vault);
        l.p.pos.z + 30.0
    };
    let (short, long) = (reach(Glove::Runner), reach(Glove::VaultHook));
    println!("vault from {short:.2} m, with the hook from {long:.2} m");
    assert!(long > short + 0.6);
}

#[test]
fn the_vault_hook_forgives_six_metres_after_a_vault() {
    // Over a rail at the edge of a roof, and down.
    let survive = |glove: Glove, drop: f32| {
        let roof = slab([-10.0, -2.0, -20.0], [10.0, 0.0, 10.0]);
        let rail = slab([-10.0, 0.0, -19.9], [10.0, 1.0, -19.6]);
        let floor = slab([-90.0, -drop - 2.0, -200.0], [90.0, -drop, 60.0]);
        let mut l = midair(&[roof, rail, floor], Vec3::new(0.0, 0.05, 5.0), Vec3::new(0.0, 0.0, -10.7));
        l.p.loadout.glove = glove;
        l.p.vault_mode = VaultMode::Speed;
        l.vaults = true;
        l.forward();
        l.until(6.0, |p| p.pos.z < -20.5);
        l.input.wish = Vec2::ZERO;
        l.until(6.0, |p| p.grounded);
        l.run(0.3);
        l.p.health
    };
    let limit = |glove: Glove| (3..30).map(|d| d as f32).take_while(|d| survive(glove, *d) >= 100.0).last().unwrap();
    let (plain, hook) = (limit(Glove::Runner), limit(Glove::VaultHook));
    println!("unhurt from {plain} m after a vault, {hook} m with the hook");
    assert!((5.0..=7.0).contains(&(hook - plain)));
}

// --- anchor spots ----------------------------------------------------------------

fn over_a_canyon(glove: Glove, left: LeftGear, anchor: Vec3, vel: Vec3) -> Lab {
    let floor = slab([-90.0, -92.0, -90.0], [90.0, -90.0, 90.0]);
    let mut l = midair(&[floor], Vec3::ZERO, vel);
    l.features = Features::default().with_anchors(vec![anchor + Vec3::Y * UP]);
    (l.p.loadout.glove, l.p.loadout.left) = (glove, left);
    l.input.pitch = 0.6;
    l.tick();
    l
}

#[test]
fn a_rope_swings_from_an_anchor_spot_and_throws_forward() {
    let mut l = over_a_canyon(Glove::Runner, LeftGear::Tether, Vec3::new(0.0, 8.0, -7.0), Vec3::new(0.0, 0.0, -10.0));
    assert!(l.p.senses(&l.world, &l.features, &l.tune).anchor.is_some(), "the prompt");
    l.forward();
    tap(&mut l, left);
    assert!(l.p.state == MoveState::Tether && l.did(Trick::Tether), "{:?}", l.log);
    let rope = l.p.rope.unwrap();
    // An arc of constant length: down, through the bottom, and up the other side.
    let (mut low, mut fast) = (f32::MAX, 0f32);
    while l.p.pos.z > -11.0 {
        l.tick();
        assert_eq!(l.p.state, MoveState::Tether);
        let d = (l.p.pos + Vec3::Y * 1.2).distance(rope.anchor);
        assert!(d < rope.length + 0.05, "the rope stretched to {d} of {}", rope.length);
        low = low.min(l.p.pos.y - UP);
        fast = fast.max(l.p.vel.length());
    }
    assert!(low < -2.0 && l.p.vel.y > 2.0 && fast > 13.0, "low {low}, fastest {fast}, {}", l.p.vel);
    let v = l.p.vel;
    l.tap_jump();
    println!("swing launch at {:.1} m/s, {:.1} up", l.p.vel.length(), l.p.vel.y);
    assert!(l.did(Trick::TetherLaunch) && l.p.rope.is_none() && l.p.vel.y > v.y + 2.0 && l.p.speed() >= v.with_y(0.0).length());
}

#[test]
fn ropes_reach_twenty_eight_metres_and_both_together_forty_seven() {
    let reach = |glove: Glove, left: LeftGear| {
        (40..600).map(|d| d as f32 * 0.1).filter(|d| {
            let l = over_a_canyon(glove, left, Vec3::new(0.0, 1.64 + d * 0.6f32.sin(), -d * 0.6f32.cos()), Vec3::ZERO);
            l.p.anchor_in_reach(&l.world, &l.features, &l.tune).is_some()
        }).fold(0.0, f32::max)
    };
    let far = [(Glove::Runner, LeftGear::None), (Glove::Runner, LeftGear::Tether), (Glove::AnchorHook, LeftGear::None), (Glove::AnchorHook, LeftGear::Tether)].map(|(g, l)| reach(g, l));
    println!("anchor reach: nothing, rope, hook, both: {far:.1?}");
    assert!(far[0] == 0.0 && (far[1] - 28.0).abs() < 0.2 && (far[2] - 28.0).abs() < 0.2 && (far[3] - 47.0).abs() < 0.2);
    // Not through a wall.
    let mut l = over_a_canyon(Glove::Runner, LeftGear::Tether, Vec3::new(0.0, 6.0, -8.0), Vec3::ZERO);
    l.world = shared::BoxWorld::new(&[slab([-9.0, 190.0, -5.0], [9.0, 220.0, -4.0])]);
    assert!(l.p.anchor_in_reach(&l.world, &l.features, &l.tune).is_none());
}

#[test]
fn down_and_a_rope_stop_any_fall() {
    for (fall, ready, holds) in [(10.0, false, true), (30.0, false, false), (30.0, true, true), (60.0, true, true)] {
        let mut l = over_a_canyon(Glove::Runner, LeftGear::Tether, Vec3::new(0.0, 5.0, -6.0), Vec3::new(0.0, -fall, -5.0));
        l.input.down = ready;
        l.tick();
        tap(&mut l, left);
        assert_eq!(l.p.state == MoveState::Tether, holds, "at {fall} m/s, Down {ready}: {:?}", l.log);
        assert_eq!(l.log.contains(&MoveEvent::Denied(Denied::Catch)), !holds);
        if holds && fall >= 30.0 {
            assert!(l.did(Trick::TetherCancel));
            // The fall is swung out, not simply gone.
            l.input.down = false;
            l.run(0.25);
            assert!(l.p.speed() > 15.0, "{}", l.p.vel);
        }
    }
}

#[test]
fn each_arm_has_a_key_of_its_own() {
    // By a wall, with a rail on, and an anchor spot in view: the key of the right arm
    // swings, the key of the left one is the rail, wherever the view points.
    let wall = slab([1.6, 100.0, -90.0], [6.0, 290.0, 90.0]);
    let spot = Vec3::new(0.0, 206.0, -8.0);
    let mut l = midair(&[], Vec3::new(0.8, 0.0, 0.0), Vec3::new(0.0, 0.0, -9.0));
    l.world = shared::BoxWorld::new(&[wall]);
    l.features = Features::default().with_anchors(vec![spot]);
    (l.p.loadout.glove, l.p.loadout.left) = (Glove::AnchorHook, LeftGear::MagRail);
    l.input.pitch = 0.5;
    let (mut swing, mut bounce) = (l.p.clone(), l.p.clone());
    for (p, key) in [(&mut swing, right as fn(&mut MoveInput) -> &mut bool), (&mut bounce, left)] {
        let mut l = Lab { p: p.clone(), world: shared::BoxWorld::new(&[wall]), features: l.features.clone(), input: MoveInput { pitch: 0.5, ..Default::default() }, tune: l.tune, log: vec![], t: 0.0, vaults: false, tapped: false };
        tap(&mut l, key);
        *p = l.p.clone();
        p.events = l.log;
    }
    assert_eq!(swing.state, MoveState::Tether);
    assert!(bounce.events.contains(&MoveEvent::Trick(Trick::MagBounce)), "{:?}", bounce.events);
    // Under a cable it takes the cable, from further off than the hands go alone.
    let zip = Zipline { a: Vec3::new(2.2, UP + 3.0, 10.0), b: Vec3::new(2.2, UP - 1.0, -60.0) };
    let mut l = midair(&[], Vec3::ZERO, Vec3::new(0.0, 0.0, -8.0));
    l.features = Features::new(vec![], vec![], vec![zip]);
    l.p.loadout.left = LeftGear::Pulse;
    l.run(0.05);
    assert_eq!(l.p.state, MoveState::Air);
    tap(&mut l, left);
    assert!(l.p.state == MoveState::Zipline && !l.did(Trick::Pulse), "{:?}", l.log);
}

// --- ice axe ---------------------------------------------------------------------

fn axe_lab(vel: Vec3) -> Lab {
    let wall = slab([-60.0, -90.0, -10.0], [60.0, 90.0, -6.0]);
    let mut l = midair(&[wall], Vec3::ZERO, vel);
    l.p.loadout.left = LeftGear::IceAxe;
    l
}

#[test]
fn the_axe_reels_in_and_holds() {
    let mut l = axe_lab(Vec3::new(0.0, -6.0, 0.0));
    l.input.pitch = 0.4;
    tap(&mut l, left);
    assert!(l.p.state == MoveState::AxeHang && l.did(Trick::Axe), "{:?}", l.log);
    let stuck = l.p.rope.unwrap().anchor;
    l.run(0.9);
    let hang = l.p.pos;
    assert!((l.p.pos.z + 5.6).abs() < 0.1 && l.p.vel.length() < 0.01 && stuck.y > hang.y + 1.4, "{hang} under {stuck}");
    // For as long as it likes.
    l.run(3.0);
    assert!(l.p.state == MoveState::AxeHang && l.p.pos.distance(hang) < 0.02);
    // Up along the wall, or away with the keys.
    let mut up = Lab { p: l.p.clone(), world: shared::BoxWorld::new(&[slab([-60.0, 100.0, -10.0], [60.0, 290.0, -6.0])]), features: Features::default(), input: l.input, tune: l.tune, log: vec![], t: 0.0, vaults: false, tapped: false };
    up.tap_jump();
    assert!(up.did(Trick::AxeLeap) && up.p.vel.y > 9.0, "{}", up.p.vel);
    l.input.wish = Vec2::X;
    l.tap_jump();
    assert!(l.p.vel.x > 8.0 && l.p.vel.y > 7.0, "{}", l.p.vel);
}

#[test]
fn three_axes_an_airtime() {
    let mut l = axe_lab(Vec3::ZERO);
    let mut stuck = 0;
    for _ in 0..5 {
        l.input.pitch = 0.3;
        tap(&mut l, left);
        if l.p.state != MoveState::AxeHang {
            break;
        }
        stuck += 1;
        l.run(0.8);
        l.tap_jump();
        l.run(0.4);
    }
    assert_eq!((stuck, l.p.axe_ammo), (3, 0));
    assert!(l.log.contains(&MoveEvent::Denied(Denied::Axe)));
    // Only upright walls hold an axe, and only within nine metres.
    let far = |d: f32| {
        let mut l = midair(&[slab([-60.0, -90.0, -d - 4.0], [60.0, 90.0, -d])], Vec3::ZERO, Vec3::ZERO);
        l.p.loadout.left = LeftGear::IceAxe;
        tap(&mut l, left);
        l.p.state == MoveState::AxeHang
    };
    assert!(far(8.9) && !far(9.3));
    let mut l = Lab::new(&[runway(60.0)], Vec3::new(0.0, 0.05, 0.0));
    l.p.loadout.left = LeftGear::IceAxe;
    l.input.pitch = -0.9;
    tap(&mut l, left);
    assert!(l.p.grounded && l.p.axe_ammo == 3, "a floor is no wall");
}

#[test]
fn holding_or_tapping_the_axe_is_a_setting() {
    let hang = |tap_mode: bool, hold: bool| {
        let mut l = axe_lab(Vec3::ZERO);
        l.p.axe_tap = tap_mode;
        l.input.left = true;
        l.run(0.05);
        l.input.left = hold;
        l.run(0.8);
        l.p.state == MoveState::AxeHang
    };
    assert_eq!([hang(true, false), hang(true, true), hang(false, false), hang(false, true)], [true, true, false, true]);
}

// --- redirector and pulse ----------------------------------------------------------

#[test]
fn the_redirector_turns_all_the_speed_there_is() {
    let turn = |wish: Vec2, yaw: f32, pitch: f32| {
        let mut l = midair(&[], Vec3::ZERO, Vec3::new(0.0, -20.0, -15.0));
        l.p.loadout.left = LeftGear::Redirector;
        (l.input.wish, l.input.yaw, l.input.pitch) = (wish, yaw, pitch);
        l.input.left = true;
        l.tick();
        l.input.left = false;
        l
    };
    // Right by the keys, sharply, with the fall thrown in: 25 m/s in all.
    let l = turn(Vec2::X, 0.0, 0.0);
    println!("redirected (0, -20, -15) to {:.1}", l.p.vel);
    assert!(l.did(Trick::Pierce) && l.p.vel.x > 24.0 && l.p.vel.z.abs() < 1.0 && l.p.vel.y > 0.0);
    // No keys: exactly where the view points, even straight up.
    let l = turn(Vec2::ZERO, 0.0, 1.5);
    assert!(l.p.vel.y > 24.0, "{}", l.p.vel);
    // Once per airtime.
    let mut l = turn(Vec2::X, 0.0, 0.0);
    l.run(1.0);
    tap(&mut l, left);
    assert!(l.log.contains(&MoveEvent::Denied(Denied::Pierce)) && !l.p.pierce_ready);
    // And never from the ground.
    let mut l = Lab::full_speed(&[runway(200.0)]);
    l.p.loadout.left = LeftGear::Redirector;
    tap(&mut l, left);
    assert!(!l.did(Trick::Pierce));
}

#[test]
fn a_punch_comes_back_in_midair_only_once_both_are_gone() {
    let mut l = midair(&[], Vec3::ZERO, Vec3::ZERO);
    l.p.loadout.left = LeftGear::Pulse;
    l.input.pitch = 1.2;
    tap(&mut l, left);
    l.run(2.0);
    assert_eq!(l.p.pulse_charges(&l.tune).0, 1, "one is left, so nothing comes back");
    tap(&mut l, left);
    assert_eq!(l.p.pulse_charges(&l.tune).0, 0);
    l.run(1.1);
    assert_eq!(l.p.pulse_charges(&l.tune).0, 1);
    tap(&mut l, left);
    l.run(2.5);
    assert_eq!(l.p.pulse_charges(&l.tune).0, 0, "and only that one before landing");
}
