//! What the city offers and how it links up: cables that catch falls, skydiving,
//! doors, pads and mats, slides that link, and the flow a combo builds.

mod common;
use common::*;
use shared::glam::{Vec2, Vec3};
use shared::loadout::*;
use shared::movement::*;
use shared::world::*;

const UP: f32 = 200.0;

// --- cables ----------------------------------------------------------------------

#[test]
fn a_cable_stops_a_deadly_fall_only_for_ready_hands() {
    let zip = Zipline { a: Vec3::new(0.0, UP + 1.0, 20.0), b: Vec3::new(0.0, UP - 9.0, -60.0) };
    let fall = |vy: f32, ready: bool| {
        let mut l = midair(&[], Vec3::new(0.0, 4.0, 0.0), Vec3::new(0.0, -vy, -4.0));
        l.features = Features::new(vec![], vec![], vec![zip]);
        l.input.down = ready;
        for _ in 0..60 {
            l.tick();
            if l.p.state == MoveState::Zipline {
                break;
            }
        }
        l
    };
    assert!(fall(12.0, false).did(Trick::Zipline), "ordinary falls need nothing");
    let l = fall(40.0, false);
    assert!(l.p.state != MoveState::Zipline && l.log.iter().filter(|e| **e == MoveEvent::Denied(Denied::Catch)).count() == 1);
    for vy in [31.0, 45.0, 60.0] {
        let mut l = fall(vy, true);
        assert!(l.did(Trick::ZipCancel), "{vy}: {:?}", l.log);
        l.run(0.5);
        assert!(l.p.vel.y > -6.0 && l.p.health == 100.0);
    }
}

// --- falling a long way ------------------------------------------------------------

#[test]
fn long_falls_become_skydiving_that_can_be_steered() {
    let mut l = midair(&[], Vec3::Y * 900.0, Vec3::ZERO);
    let t = l.until(4.0, |p| p.state == MoveState::Skydive);
    println!("skydiving after {t:.2} s at {:.0} m/s", -l.p.vel.y);
    assert!((1.2..1.6).contains(&t));
    // Lying flat it levels out, and the keys carry the body across.
    l.input.wish = Vec2::X;
    l.run(4.0);
    let flat = -l.p.vel.y;
    assert!((49.0..51.0).contains(&flat) && l.p.vel.x > 14.0, "{}", l.p.vel);
    // Head first it is faster, and flat again it slows.
    l.input.pitch = -1.4;
    l.run(3.0);
    let dive = -l.p.vel.y;
    l.input.pitch = 0.0;
    l.run(1.5);
    println!("flat {flat:.0} m/s, head first {dive:.0} m/s");
    assert!(dive > 70.0 && -l.p.vel.y < 55.0);
    // Everything one does in the air still works from here.
    assert!(l.p.state.is_air());
    l.p.loadout.back = BackGear::Glider;
    l.p.loadout.left = LeftGear::Tether;
    l.features = Features::default().with_anchors(vec![l.p.pos + Vec3::new(4.0, 6.0, -2.0)]);
    l.input.wish = Vec2::ZERO;
    l.input.down = true;
    l.tick();
    l.input.left = true;
    l.features.anchors[0] = l.p.pos + Vec3::new(0.0, 6.0, -5.0);
    l.tick();
    assert_eq!(l.p.state, MoveState::Tether, "{:?}", l.log);
}

#[test]
fn mats_take_any_fall_and_pads_throw_back_up() {
    let floor = slab([-30.0, -2.0, -30.0], [30.0, 0.0, 30.0]);
    let up = Vec3::Y * UP;
    for vy in [20.0, 45.0, 62.0, 74.0] {
        let mut l = midair(&[floor], Vec3::Y * 20.0, Vec3::Y * -vy);
        l.features = Features::new(vec![], vec![LandingMat { pos: up, half: Vec2::splat(3.0) }], vec![]);
        l.until(3.0, |p| p.grounded);
        l.run(0.3);
        assert!(l.p.health == 100.0 && l.log.contains(&MoveEvent::MatLanding), "{vy}: {}", l.p.health);
        let mut l = midair(&[floor], Vec3::Y * 20.0, Vec3::Y * -vy);
        l.features = Features::new(vec![Pad { pos: up, radius: 1.2, launch: Vec3::Y * 16.0 }], vec![], vec![]);
        l.until(3.0, |p| p.vel.y > 10.0);
        assert!(l.p.health == 100.0 && l.did(Trick::Springboard), "{vy}");
    }
}

// --- doors -----------------------------------------------------------------------

#[test]
fn doors_give_way_and_cost_nothing() {
    let door = Door { pos: Vec3::new(0.0, 0.0, -20.0), normal: Vec3::Z, half_width: 0.8, height: 2.2 };
    let through = |speed: Option<f32>| {
        let mut l = Lab::new(&[runway(200.0)], Vec3::new(0.0, 0.05, 0.0));
        l.features = Features::default().with_doors(vec![door]);
        l.forward();
        l.input.walk = speed.is_none();
        let mut before = 0.0;
        while l.p.pos.z > -24.0 {
            if l.p.pos.z > -18.5 {
                before = l.p.speed();
            }
            l.tick();
        }
        (l, before)
    };
    let (l, before) = through(Some(10.7));
    assert!(l.did(Trick::DoorSmash) && l.log.contains(&MoveEvent::Door { index: 0, hard: true }));
    assert!(l.p.speed() >= before, "{before} -> {}", l.p.speed());
    // At a walk it just opens. And it opens once, until it has closed again.
    let (mut l, _) = through(None);
    assert!(l.log.contains(&MoveEvent::Door { index: 0, hard: false }) && !l.did(Trick::DoorSmash));
    assert_eq!(l.p.doors_open.len(), 1);
    l.input.wish = Vec2::ZERO;
    l.run(15.0);
    assert!(l.p.doors_open.is_empty());
    // Past it is not through it.
    let mut l = Lab::new(&[runway(200.0)], Vec3::new(3.0, 0.05, 0.0));
    l.features = Features::default().with_doors(vec![door]);
    l.forward().until(5.0, |p| p.pos.z < -24.0);
    assert!(l.p.doors_open.is_empty());
}

// --- slides ----------------------------------------------------------------------

#[test]
fn slides_turn_tightly() {
    let mut l = Lab::full_speed(&[runway(300.0)]);
    l.input.down = true;
    l.run(0.1);
    assert_eq!(l.p.state, MoveState::Slide);
    let v = l.p.speed();
    // A right angle within half a second, with next to nothing lost.
    l.input.wish = Vec2::X;
    l.run(0.45);
    let angle = l.p.vel.x.atan2(-l.p.vel.z).to_degrees();
    println!("a slide turns {angle:.0} degrees in 0.45 s, {v:.1} -> {:.1} m/s", l.p.speed());
    assert!(angle > 80.0 && l.p.speed() > v - 2.0 && l.p.state == MoveState::Slide);
}

#[test]
fn a_roll_flows_into_a_slide() {
    let floor = slab([-300.0, -2.0, -300.0], [300.0, 0.0, 300.0]);
    let mut l = midair(&[floor], Vec3::Y * 9.0, Vec3::new(0.0, 0.0, -11.0));
    l.forward().until(3.0, |p| p.vel.y < -18.0);
    l.input.down = true;
    l.until(1.0, |p| p.state == MoveState::Roll);
    let v = l.p.speed();
    l.until(0.4, |p| p.state == MoveState::Slide);
    assert!(l.p.speed() >= v && l.p.health == 100.0, "{v} -> {}", l.p.speed());
}

#[test]
fn a_speed_vault_out_of_a_slide_gives_more_and_slides_on_later() {
    let vault = |slide: bool| {
        let mut l = Lab::full_speed(&[slab([-30.0, -2.0, -34.0], [30.0, 0.0, 10.0]), slab([-5.0, 0.0, -30.4], [5.0, 1.0, -30.0]), slab([-90.0, -12.0, -300.0], [90.0, -7.0, -34.0])]);
        l.p.vault_mode = VaultMode::Speed;
        l.until(5.0, |p| p.pos.z < -26.0);
        l.p.vel = Vec3::new(0.0, 0.0, -13.0);
        l.input.down = slide;
        l.vaults = true;
        l.until(2.0, |p| p.state == MoveState::Vault);
        l.tick();
        let v = l.p.speed();
        l.input.down = false;
        l.until(1.0, |p| p.state != MoveState::Vault);
        // One tap in the air, well before the ground.
        l.input.down = true;
        l.run(0.05);
        l.input.down = false;
        l.until(3.0, |p| p.grounded);
        l.tick();
        (v, l.p.state)
    };
    let (plain, slid) = (vault(false), vault(true));
    println!("speed vault at 13 m/s: {:.1}, out of a slide {:.1}", plain.0, slid.0);
    assert!(slid.0 > plain.0 + 0.7, "{plain:?} {slid:?}");
}

// --- flow ------------------------------------------------------------------------

#[test]
fn flow_builds_over_fifty_seconds_and_gear_takes_its_share() {
    let best = |loadout: Loadout| {
        let mut l = Lab::new(&[runway(20.0)], Vec3::new(0.0, 0.05, 0.0));
        l.p.loadout = loadout;
        l.tick();
        // Something new every second keeps the combo going.
        let moves = [Trick::LongJump, Trick::Wallrun, Trick::Coil, Trick::Slide, Trick::Roll];
        let mut at = vec![];
        for s in 0..60 {
            l.p.flow.add(moves[s % 5]);
            at.push(l.p.flow.percent());
            l.run(1.0);
        }
        at
    };
    let bare = best(Loadout { glove: Glove::Bare, ..Default::default() });
    println!("flow with nothing on: {:.0}% at once, {:.0}% after 25 s, {:.0}% after 50 s", bare[0], bare[25], bare[50]);
    assert!(bare[0] == 0.0 && (bare[25] - 150.0).abs() < 7.0 && (bare[51] - 300.0).abs() < 0.1 && bare[59] == bare[52]);
    let geared = best(Loadout { glove: Glove::Twin, left: LeftGear::MagRail, back: BackGear::Glider, leg: LegGear::Impact, hip: HipGear::Can, ..Default::default() });
    let want = 300.0 - (30 + 60 + 30 + 20 + 10) as f32;
    assert!((geared[55] - want).abs() < 0.1, "{} not {want}", geared[55]);
}

#[test]
fn flow_multiplies_the_score_and_nothing_else() {
    let mut a = shared::tricks::Flow::default();
    let mut b = a;
    b.ramp = 1.0;
    a.add(Trick::LongJump);
    b.add(Trick::LongJump);
    assert!((b.score / a.score - 4.0).abs() < 1e-4, "300% on top is four times");
    assert_eq!((a.meter, a.tier), (b.meter, b.tier));
    // It ends with the combo; what the loadout allows does not.
    b.best = 120.0;
    b.reset();
    assert_eq!((b.ramp, b.best, b.chain), (0.0, 120.0, 0));
}
