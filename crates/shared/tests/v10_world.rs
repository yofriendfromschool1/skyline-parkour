//! V10 world & breakable glass verification tests.

use shared::glam::Vec3;
use shared::movement::{DoorAct, GLASS_SHATTER_SPEED, MoveEvent, MoveInput, PlayerSim, Tuning};
use shared::world::{BoxWorld, CollisionWorld, Door, DoorKind, Features, Role, Solid, Surface, Tag};

fn make_pane_world() -> (BoxWorld, Features) {
    let floor = Solid::from_min_max(Vec3::new(-40.0, -1.0, -40.0), Vec3::new(40.0, 0.0, 40.0), Surface::Concrete, Role::Ground);
    let pane = Door { pos: Vec3::new(0.0, 0.0, 0.0), normal: Vec3::Z, half_width: 1.5, height: 2.8, kind: DoorKind::Pane };
    let leaf = pane.leaf();
    let features = Features::new(vec![], vec![], vec![]).with_doors(vec![pane]);
    let world = BoxWorld::tagged([(&floor, Tag::Fixed), (&leaf, Tag::Leaf(0))], 1);
    (world, features)
}

#[test]
fn breakable_glass_shatters_only_above_high_speed_and_preserves_momentum() {
    let tune = Tuning::default();

    // 1. Slow run (< 11.5 m/s) MUST NOT shatter the glass pane.
    let (world_slow, feat_slow) = make_pane_world();
    let mut sim_slow = PlayerSim::new(Vec3::new(0.0, 0.0, 2.0), 0.0);
    sim_slow.grounded = true;
    sim_slow.vel = Vec3::new(0.0, 0.0, -7.0);
    let mut broke_slow = false;
    for _ in 0..45 {
        sim_slow.step(&MoveInput { wish: shared::glam::Vec2::Y, ..Default::default() }, &world_slow, &feat_slow, &tune, 1.0 / 120.0);
        if sim_slow.events.iter().any(|e| matches!(e, MoveEvent::Door { act: DoorAct::Smash, .. })) {
            broke_slow = true;
        }
    }
    assert!(!broke_slow, "slow movement (< {GLASS_SHATTER_SPEED} m/s) must NOT break interior glass");
    assert!(!world_slow.door_open(0), "glass collider must stay solid below {GLASS_SHATTER_SPEED} m/s");

    // 2. High-speed burst (>= 11.5 m/s) MUST shatter the pane and preserve ~95% horizontal speed!
    let (world_fast, feat_fast) = make_pane_world();
    let mut sim_fast = PlayerSim::new(Vec3::new(0.0, 0.0, 0.8), 0.0);
    sim_fast.grounded = true;
    sim_fast.vel = Vec3::new(0.0, 0.0, -14.0);
    let mut smashed = false;
    let mut post_speed = 0.0;
    for _ in 0..15 {
        sim_fast.step(&MoveInput::default(), &world_fast, &feat_fast, &tune, 1.0 / 120.0);
        if sim_fast.events.iter().any(|e| matches!(e, MoveEvent::Door { index: 0, act: DoorAct::Smash })) {
            smashed = true;
            post_speed = sim_fast.speed();
            break;
        }
    }
    assert!(smashed, "high-speed impact (>= {GLASS_SHATTER_SPEED} m/s) must shatter interior glass pane");
    assert!(world_fast.door_open(0), "shattered pane collider must disable immediately");
    assert!((12.0..=14.0).contains(&post_speed), "shattering must preserve ~95% momentum, got {post_speed:.2} m/s");

    // 3. Reset immediately restores the shattered pane.
    world_fast.reset_doors();
    assert!(!world_fast.door_open(0), "reset_doors must restore shattered pane to intact");
}

#[test]
fn solid_non_interior_facade_glass_never_breaks() {
    let tune = Tuning::default();
    let floor = Solid::from_min_max(Vec3::new(-40.0, -1.0, -40.0), Vec3::new(40.0, 0.0, 40.0), Surface::Concrete, Role::Ground);
    let wall = Solid::from_min_max(Vec3::new(-4.0, 0.0, -0.5), Vec3::new(4.0, 12.0, 0.5), Surface::FacadeGlass, Role::Building);
    let features = Features::new(vec![], vec![], vec![]);
    let world = BoxWorld::new([&floor, &wall]);

    let mut sim = PlayerSim::new(Vec3::new(0.0, 0.0, 2.0), 0.0);
    sim.grounded = true;
    sim.vel = Vec3::new(0.0, 0.0, -25.0);
    for _ in 0..30 {
        sim.step(&MoveInput::default(), &world, &features, &tune, 1.0 / 120.0);
    }
    assert!(sim.pos.z > 0.5, "non-interior FacadeGlass building wall must NEVER break (got z={:.2})", sim.pos.z);
    assert!(sim.events.iter().all(|e| !matches!(e, MoveEvent::Door { act: DoorAct::Smash, .. })));
}
