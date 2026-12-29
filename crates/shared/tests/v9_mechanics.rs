//! V9 Milestone 1 headless verification tests:
//! - Climbable Metal Trusses: climb up (`W`), top-out, climb down (`S`/`Ctrl`), kick-off (`Space`).
//! - Truss Fall-Catch: timed `Shift` (`0..=180 ms`) cancels lethal fall damage; missing `Shift`
//!   or pressing too early kills.
//! - 5-slot Saved Positions: independent slots, strict `0.50 s` continuous grounded requirement,
//!   jump reset, velocity/fall reset on load.
//! - Legacy SLJ launch direction: strict horizontal WASD vector (zero WASD = straight UP),
//!   completely invariant across camera pitches (`-75°`, `0°`, `+75°`).

use glam::{Vec2, Vec3};
use shared::SIM_DT;
use shared::movement::{MoveEvent, MoveInput, MoveState, PlayerSim, TRUSS_CATCH_WINDOW, Trick, Tuning};
use shared::saved_pos::{SAVE_GROUND_MIN, SAVE_SLOTS, SaveReject, SavedSlots};
use shared::world::{BoxWorld, Features, Role, Solid, Surface, Truss};

fn truss_arena() -> (BoxWorld, Features, Truss) {
    // Solid ground floor + 14 m tall building wall behind z = 0, with a 12 m vertical truss on +Z face.
    let solids = [
        Solid::from_min_max(Vec3::new(-40.0, -2.0, -40.0), Vec3::new(40.0, 0.0, 40.0), Surface::Concrete, Role::Ground),
        Solid::from_min_max(Vec3::new(-12.0, 0.0, -12.0), Vec3::new(12.0, 12.0, 0.0), Surface::Concrete, Role::Building),
    ];
    let truss = Truss {
        base: Vec3::new(0.0, 0.0, 0.05),
        normal: Vec3::Z,
        half_width: 0.75,
        height: 12.0,
        pipe: false,
    };
    let world = BoxWorld::new(&solids);
    let features = Features::new(vec![], vec![], vec![]).with_trusses(vec![truss]);
    (world, features, truss)
}

#[test]
fn truss_climb_up_down_kickoff_and_top_out() {
    let (world, features, _) = truss_arena();
    let tune = Tuning::default();

    // Start on ground just in front of the truss facing north (-Z) into it.
    let mut sim = PlayerSim::new(Vec3::new(0.0, 0.0, 0.85), 0.0);
    let mut saw_truss = false;
    let mut saw_step = false;
    let mut topped_out = false;

    for _ in 0..420 {
        let input = MoveInput { wish: Vec2::Y, yaw: 0.0, ..Default::default() };
        sim.step(&input, &world, &features, &tune, SIM_DT);
        if sim.state == MoveState::Truss {
            saw_truss = true;
        }
        if sim.events.contains(&MoveEvent::Step) && saw_truss {
            saw_step = true;
        }
        if sim.grounded && sim.pos.y >= 11.9 {
            topped_out = true;
            break;
        }
    }
    assert!(saw_truss, "runner should grab and enter MoveState::Truss");
    assert!(saw_step, "climbing rungs should emit MoveEvent::Step");
    assert!(topped_out, "climbing to the top should top-out onto the roof cleanly (got y={})", sim.pos.y);

    // Climb down with `S` and fast-slide with `Ctrl`.
    let mut sim_down = PlayerSim::new(Vec3::new(0.0, 8.0, 0.65), 0.0);
    sim_down.grounded = false;
    for _ in 0..10 {
        sim_down.step(&MoveInput { wish: Vec2::Y, yaw: 0.0, ..Default::default() }, &world, &features, &tune, SIM_DT);
        if sim_down.state == MoveState::Truss {
            break;
        }
    }
    assert_eq!(sim_down.state, MoveState::Truss);
    let start_y = sim_down.pos.y;
    for _ in 0..40 {
        sim_down.step(&MoveInput { wish: Vec2::new(0.0, -1.0), yaw: 0.0, ..Default::default() }, &world, &features, &tune, SIM_DT);
    }
    assert!(sim_down.pos.y < start_y - 1.2, "holding S should climb down ({} -> {})", start_y, sim_down.pos.y);

    // Kick off with fresh Space + outward direction.
    for _ in 0..20 {
        sim_down.step(&MoveInput { yaw: 0.0, ..Default::default() }, &world, &features, &tune, SIM_DT);
    }
    sim_down.step(&MoveInput { jump: true, wish: Vec2::new(0.0, -1.0), yaw: 0.0, ..Default::default() }, &world, &features, &tune, SIM_DT);
    assert_eq!(sim_down.state, MoveState::Air, "fresh Space should kick cleanly off the truss");
    assert!(sim_down.vel.z > 2.0, "kick-off should push outward along truss normal (+Z), got {}", sim_down.vel);
}

#[test]
fn truss_shift_fall_catch_saves_from_lethal_fall_only_when_timed() {
    let solids = [
        Solid::from_min_max(Vec3::new(-40.0, -2.0, -40.0), Vec3::new(40.0, 0.0, 40.0), Surface::Concrete, Role::Ground),
        Solid::from_min_max(Vec3::new(-12.0, 0.0, -12.0), Vec3::new(12.0, 22.0, 0.0), Surface::Concrete, Role::Building),
    ];
    let truss = Truss {
        base: Vec3::new(0.0, 0.0, 0.05),
        normal: Vec3::Z,
        half_width: 0.85,
        height: 20.0,
        pipe: false,
    };
    let world = BoxWorld::new(&solids);
    let features = Features::new(vec![], vec![], vec![]).with_trusses(vec![truss]);
    let tune = Tuning::default();

    // Helper: drop from lethal height (y = 58 m, falling strictly alongside the truss at z = 0.65).
    // If `shift_lead_ms` is Some(lead), press Shift approximately `lead` ms before crossing y = 20 m.
    let run_drop = |shift_lead_s: Option<f32>| -> (PlayerSim, bool, bool) {
        let mut sim = PlayerSim::new(Vec3::new(0.0, 58.0, 0.65), 0.0);
        sim.grounded = false;
        let mut saw_catch = false;
        let mut saw_trick = false;
        let mut shift_pressed = false;
        let mut t = 0.0f32;
        // Free-fall from 58 m to 20 m (delta y = 38 m) under gravity_down.
        let t_impact = (2.0 * 38.0 / tune.gravity_down).sqrt();
        for _ in 0..320 {
            let press_down = match shift_lead_s {
                Some(lead) if !shift_pressed && t >= t_impact - lead => {
                    shift_pressed = true;
                    true
                }
                _ => false,
            };
            let input = MoveInput { yaw: 0.0, down: press_down, ..Default::default() };
            sim.step(&input, &world, &features, &tune, SIM_DT);
            t += SIM_DT;
            if sim.events.contains(&MoveEvent::TrussCatch) {
                saw_catch = true;
            }
            if sim.events.contains(&MoveEvent::Trick(Trick::TrussCatch)) {
                saw_trick = true;
            }
            if sim.state == MoveState::Truss || sim.state == MoveState::Dead {
                break;
            }
        }
        (sim, saw_catch, saw_trick)
    };

    // 1. Timed Shift (~80 ms before truss contact, inside 180 ms window) -> SURVIVES at 100 HP!
    let (saved, saw_catch, saw_trick) = run_drop(Some(0.080));
    const { assert!(TRUSS_CATCH_WINDOW >= 0.180 - 1e-4); }
    assert_eq!(saved.state, MoveState::Truss, "timed Shift fall-catch must grab truss");
    assert_eq!(saved.health, 100.0, "timed Shift fall-catch must cancel all lethal fall damage");
    assert!(saw_catch && saw_trick, "must emit MoveEvent::TrussCatch and Trick::TrussCatch");

    // 2. NO Shift -> takes real lethal fall damage and dies!
    let (no_shift, catch_none, _) = run_drop(None);
    assert!(!catch_none, "should not catch without Shift");
    assert!(
        no_shift.state == MoveState::Dead || no_shift.health < 100.0,
        "hitting a truss from lethal height without Shift must deal real damage (state={:?}, hp={})",
        no_shift.state,
        no_shift.health
    );

    // 3. Shift pressed too early (~320 ms before contact, outside 180 ms window) -> real damage/death!
    let (too_early, catch_early, _) = run_drop(Some(0.320));
    assert!(!catch_early, "Shift pressed >180 ms early must NOT catch lethal fall");
    assert!(
        too_early.state == MoveState::Dead || too_early.health < 100.0,
        "early Shift must not prevent fall damage (state={:?}, hp={})",
        too_early.state,
        too_early.health
    );
}

#[test]
fn saved_positions_five_slots_and_strict_half_second_ground_rule() {
    let ground = BoxWorld::new(&[Solid::from_min_max(Vec3::new(-50.0, -2.0, -50.0), Vec3::new(50.0, 0.0, 50.0), Surface::Concrete, Role::Ground)]);
    let features = Features::new(vec![], vec![], vec![]);
    let tune = Tuning::default();
    let mut sim = PlayerSim::new(Vec3::new(0.0, 0.0, 0.0), 0.25);
    let mut slots = SavedSlots::default();

    // Stand grounded for 0.45 s (< 0.50 s) -> strictly rejected!
    let idle = MoveInput { yaw: 0.25, pitch: -0.1, ..Default::default() };
    for _ in 0..54 {
        sim.step(&idle, &ground, &features, &tune, SIM_DT);
    }
    assert!(sim.grounded_time >= 0.44 && sim.grounded_time < SAVE_GROUND_MIN - 0.01, "got {}", sim.grounded_time);
    let rej = slots.save(0, &sim).unwrap_err();
    assert!(matches!(rej, SaveReject::GroundedTooShort { .. }));
    assert_eq!(rej.message(), "Stand grounded for 0.5s to save");

    // Advance past 0.50 s continuous grounded -> accepted!
    for _ in 0..8 {
        sim.step(&idle, &ground, &features, &tune, SIM_DT);
    }
    assert!(sim.grounded_time >= SAVE_GROUND_MIN);
    assert!(slots.save(0, &sim).is_ok());

    // Store 5 completely independent slots.
    for i in 0..SAVE_SLOTS {
        sim.teleport(Vec3::new(i as f32 * 5.0, 0.0, -(i as f32) * 3.0), i as f32 * 0.4);
        sim.pitch = -0.05 * i as f32;
        sim.grounded = true;
        sim.grounded_time = 0.60;
        assert!(slots.save(i, &sim).is_ok(), "slot {i} should save");
    }
    assert_eq!(slots.filled_count(), 5);

    // Jumping immediately resets grounded_time to 0 and airborne save is rejected.
    sim.step(&MoveInput { jump: true, yaw: sim.yaw, ..Default::default() }, &ground, &features, &tune, SIM_DT);
    assert_eq!(sim.grounded_time, 0.0);
    assert_eq!(slots.save(0, &sim), Err(SaveReject::Airborne));

    // Loading restores exact pos/yaw/pitch and zeroes velocity & fall risk.
    sim.teleport(Vec3::new(0.0, 40.0, 0.0), 0.0);
    sim.grounded = false;
    sim.vel = Vec3::new(14.0, -32.0, -9.0);
    assert!(sim.fall_risk(&ground, &tune).is_some(), "high-speed drop should have active fall risk");
    let loaded = slots.load(3, &mut sim).expect("slot 3 filled");
    assert!((sim.pos - loaded.pos).length() < 1e-4);
    assert!((sim.yaw - loaded.yaw).abs() < 1e-4);
    assert!((sim.pitch - loaded.pitch).abs() < 1e-4);
    assert_eq!(sim.vel, Vec3::ZERO);
    assert!(
        matches!(sim.fall_risk(&ground, &tune), None | Some((shared::movement::FallRisk::Safe, _))),
        "loading slot must clear active fall risk (got {:?})",
        sim.fall_risk(&ground, &tune)
    );
    assert_eq!(sim.grounded_time, 0.0);
    sim.step(&idle, &ground, &features, &tune, SIM_DT);
    assert!(sim.grounded && sim.health == 100.0 && sim.fall_risk(&ground, &tune).is_none());
    assert!(sim.grounded_time > 0.0);
    // Slot 0 remains independent.
    let s0 = slots.get(0).unwrap();
    assert!((s0.pos - Vec3::ZERO).length() < 1e-4);
}

#[test]
fn legacy_slj_follows_strict_wasd_invariant_to_camera_pitch() {
    let tune = Tuning::default();
    let features = Features::new(vec![], vec![], vec![]);

    // Wall behind the runner (normal = +Z) when runner faces North (yaw = 0).
    let back_wall = BoxWorld::new(&[
        Solid::from_min_max(Vec3::new(-40.0, -2.0, -40.0), Vec3::new(40.0, 0.0, 40.0), Surface::Concrete, Role::Ground),
        Solid::from_min_max(Vec3::new(-12.0, 0.0, 0.65), Vec3::new(12.0, 20.0, 4.0), Surface::Concrete, Role::Building),
    ]);
    // Side wall on the runner's right (normal = -X) for testing pure `S` (back) SLJ away from wall blocking.
    let side_wall = BoxWorld::new(&[
        Solid::from_min_max(Vec3::new(-40.0, -2.0, -40.0), Vec3::new(40.0, 0.0, 40.0), Surface::Concrete, Role::Ground),
        Solid::from_min_max(Vec3::new(0.65, 0.0, -12.0), Vec3::new(4.0, 20.0, 12.0), Surface::Concrete, Role::Building),
    ]);

    let fire_slj = |world: &BoxWorld, wish: Vec2, pitch_deg: f32| -> Vec3 {
        let mut sim = PlayerSim::new(Vec3::new(0.0, 6.0, 0.0), 0.0);
        sim.grounded = false;
        sim.vel = Vec3::new(0.0, -1.0, 0.0);
        let pitch = pitch_deg.to_radians();
        // Prime Charge first, then press Jump + held WASD.
        sim.step(&MoveInput { wish, yaw: 0.0, pitch, charge: true, ..Default::default() }, world, &features, &tune, SIM_DT);
        sim.step(&MoveInput { wish, yaw: 0.0, pitch, jump: true, ..Default::default() }, world, &features, &tune, SIM_DT);
        sim.vel
    };

    // 1. ZERO WASD held -> purely straight UP regardless of extreme camera pitch!
    let mut none_vys = Vec::new();
    for p in [-75.0f32, 0.0, 75.0] {
        let v = fire_slj(&back_wall, Vec2::ZERO, p);
        let horiz = Vec2::new(v.x, v.z).length();
        assert!(horiz < 0.05, "no-WASD SLJ at pitch {p}° must launch straight up (got v={v})");
        assert!(v.y > 6.0, "no-WASD SLJ should launch upward (got v={v})");
        none_vys.push(v.y);
    }
    assert!((none_vys[0] - none_vys[1]).abs() < 0.05 && (none_vys[1] - none_vys[2]).abs() < 0.05, "vy must not depend on camera pitch: {none_vys:?}");

    // 2. Held WASD directions -> strictly match horizontal WASD vector (facing yaw = 0: W=-Z, D=+X, A=-X, S=+Z).
    let cases: [(&str, &BoxWorld, Vec2, Vec2); 5] = [
        ("W", &back_wall, Vec2::new(0.0, 1.0), Vec2::new(0.0, -1.0)),
        ("A", &back_wall, Vec2::new(-1.0, 0.0), Vec2::new(-1.0, 0.0)),
        ("D", &back_wall, Vec2::new(1.0, 0.0), Vec2::new(1.0, 0.0)),
        ("W+D", &back_wall, Vec2::new(1.0, 1.0), Vec2::new(1.0, -1.0).normalize()),
        ("S", &side_wall, Vec2::new(0.0, -1.0), Vec2::new(0.0, 1.0)),
    ];
    for (name, world, wish, expected_xz) in cases {
        let mut ref_v: Option<Vec3> = None;
        for p in [-75.0f32, 0.0, 75.0] {
            let v = fire_slj(world, wish, p);
            let h = Vec2::new(v.x, v.z);
            assert!(h.length() > 1.0, "{name} SLJ should have horizontal velocity, got {v}");
            let dir = h.normalize();
            let dot = dir.dot(expected_xz);
            assert!(dot > 0.999, "{name} SLJ at pitch {p}° deviated from WASD: expected {expected_xz}, got {dir} (dot={dot})");
            if let Some(rv) = ref_v {
                assert!((v - rv).length() < 0.05, "{name} SLJ must be pitch-invariant: {rv} vs {v}");
            } else {
                ref_v = Some(v);
            }
        }
    }
}
