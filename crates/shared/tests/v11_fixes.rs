//! V11a Milestone 1 tests: swept pre-collision breakable glass shattering & Starter Plaza placement.

use shared::city::{City, District};
use shared::glam::{Vec2, Vec3};
use shared::movement::{DoorAct, GLASS_SHATTER_SPEED, MoveEvent, MoveInput, PlayerSim, Trick, Tuning};
use shared::world::{CollisionWorld, Door, DoorKind, Features, Role, Solid, Surface, Tag};
use shared::{BoxWorld, DEFAULT_SEED, GameMode, SIM_DT};

fn glass_lab(speed: f32, grounded: bool) -> (PlayerSim, BoxWorld, Features, Tuning) {
    let door = Door {
        pos: Vec3::new(0.0, 0.0, -10.0),
        normal: Vec3::Z,
        half_width: 1.4,
        height: 2.8,
        kind: DoorKind::Pane,
    };
    let floor = Solid::from_min_max(Vec3::new(-10.0, -1.0, -30.0), Vec3::new(10.0, 0.0, 10.0), Surface::Concrete, Role::Ground);
    let left_wall = Solid::from_min_max(Vec3::new(-10.0, 0.0, -10.1), Vec3::new(-1.4, 5.0, -9.9), Surface::Concrete, Role::Building);
    let right_wall = Solid::from_min_max(Vec3::new(1.4, 0.0, -10.1), Vec3::new(10.0, 5.0, -9.9), Surface::Concrete, Role::Building);
    let leaf = door.leaf();
    let solids = [floor, left_wall, right_wall];
    let world = BoxWorld::tagged(solids.iter().map(|s| (s, Tag::Fixed)).chain([(&leaf, Tag::Leaf(0))]), 1);
    let features = Features::default().with_doors(vec![door]);
    let tune = Tuning::default();
    let mut p = PlayerSim::new(Vec3::new(0.0, if grounded { 0.02 } else { 0.6 }, -7.5), 0.0);
    p.grounded = grounded;
    p.vel = Vec3::new(0.0, 0.0, -speed);
    (p, world, features, tune)
}

#[test]
fn breakable_glass_threshold_is_ten_point_five_ms() {
    assert!((GLASS_SHATTER_SPEED - 10.5).abs() < 1e-4);
}

#[test]
fn hitting_interior_glass_at_11_5_and_22_ms_shatters_immediately_without_stopping() {
    for (speed, grounded) in [(11.5, true), (11.5, false), (22.0, true), (22.0, false)] {
        let (mut p, world, features, tune) = glass_lab(speed, grounded);
        let input = MoveInput { wish: Vec2::Y, ..Default::default() };
        let mut smashed = false;
        let mut scored_smash = false;
        let mut speed_before_smash = speed;
        let mut speed_on_smash = 0.0f32;
        for _ in 0..80 {
            let pre = p.speed();
            p.step(&input, &world, &features, &tune, SIM_DT);
            for e in &p.events {
                match e {
                    MoveEvent::Door { index: 0, act: DoorAct::Smash } => {
                        assert!(world.door_open(0), "collider must disable immediately on shatter");
                        speed_before_smash = pre;
                        speed_on_smash = p.speed();
                        smashed = true;
                    }
                    MoveEvent::Trick(Trick::DoorSmash) => {
                        scored_smash = true;
                    }
                    _ => {}
                }
            }
            if p.pos.z < -10.5 {
                break;
            }
        }
        assert!(smashed && scored_smash, "glass at {speed} m/s (grounded={grounded}) failed to shatter/score!");
        assert!(p.pos.z < -10.5, "runner stopped at glass instead of passing through ({speed} m/s, z={})", p.pos.z);
        assert!(
            speed_on_smash >= speed_before_smash * 0.90,
            "lost too much speed smashing glass at {speed} m/s (grounded={grounded}): {speed_before_smash:.2} -> {speed_on_smash:.2} m/s"
        );
        if !grounded {
            assert!(speed_on_smash >= speed * 0.92, "airborne dash at {speed} m/s lost speed: {speed_on_smash:.2} m/s");
        }
    }
}

#[test]
fn slow_walk_into_glass_stays_blocked() {
    let (mut p, world, features, tune) = glass_lab(6.0, true);
    let input = MoveInput { wish: Vec2::Y, ..Default::default() };
    for _ in 0..90 {
        p.step(&input, &world, &features, &tune, SIM_DT);
        assert!(!p.events.iter().any(|e| matches!(e, MoveEvent::Door { act: DoorAct::Smash, .. })));
    }
    assert!(!world.door_open(0));
    assert!(p.pos.z > -10.0, "slow walk passed through unbroken glass: z={}", p.pos.z);
}

#[test]
fn starter_plaza_has_prominent_breakable_glass_in_legacy_and_reborn() {
    for mode in [GameMode::Legacy, GameMode::Reborn] {
        let city = City::generate_mode(DEFAULT_SEED, mode);
        let spawn = city.spawn(District::Starter);
        let near_panes: Vec<_> = city
            .features
            .doors
            .iter()
            .filter(|d| d.kind == DoorKind::Pane && d.pos.distance(spawn.pos) < 60.0)
            .collect();
        assert!(!near_panes.is_empty(), "{mode:?} has no breakable glass panes near Starter Plaza spawn {}", spawn.pos);
    }
}
