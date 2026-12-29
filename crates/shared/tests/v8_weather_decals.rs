//! V8 Milestone 2 tests: bounded snow/wet shoe footprint ring buffer, deterministic
//! puddle noise, Starter Plaza spawn-bordering enterable buildings, and generous 2.8 m
//! door interaction detection.

use shared::climate::{
    Air, FOOTPRINT_CAP, FootprintKind, FootprintPool, WET_PRINT_LIFE,
    WET_TRAIL_STEPS, puddle_depth, snow_cover,
};
use shared::city::{City, District};
use shared::glam::{Vec2, Vec3, Vec3Swizzles};
use shared::movement::{PlayerSim, yaw_of};
use shared::DEFAULT_SEED;

#[test]
fn footprint_ring_buffer_is_strictly_bounded_at_160_across_thousands_of_steps() {
    let mut pool = FootprintPool::new();
    assert_eq!(pool.capacity(), FOOTPRINT_CAP);
    assert_eq!(FOOTPRINT_CAP, 160);

    let snow_air = Air { snow: 1.0, white: 1.0, ..Air::default() };
    let mut last_right = None;
    for i in 0..2000usize {
        let p = Vec3::new(i as f32 * 0.85, 18.0, 0.0);
        let (slot, fp) = pool
            .stamp_step(p, 0.35, snow_air, true)
            .expect("snow step outdoors must stamp a footprint");
        assert_eq!(slot, i % FOOTPRINT_CAP);
        assert_eq!(fp.kind, FootprintKind::Snow);
        if let Some(prev) = last_right {
            assert_ne!(fp.right_foot, prev, "must alternate left and right shoes");
        }
        last_right = Some(fp.right_foot);
        // Strictly capped: never grows beyond 160!
        assert_eq!(pool.capacity(), FOOTPRINT_CAP);
        assert!(pool.active_count() <= FOOTPRINT_CAP);
    }
    assert_eq!(pool.active_count(), FOOTPRINT_CAP);

    // Smooth fade over 18-25 s (SNOW_PRINT_LIFE = 22.0 s).
    pool.tick(10.0);
    assert_eq!(pool.active_count(), FOOTPRINT_CAP);
    assert!(pool.slots()[0].unwrap().opacity() > 0.9);
    pool.tick(8.5); // 18.5 s: fading smoothly but still visible
    let mid_alpha = pool.slots()[0].unwrap().opacity();
    assert!((0.05..0.65).contains(&mid_alpha), "expected fading snow print at 18.5 s, got {mid_alpha}");
    pool.tick(4.0); // 22.5 s: expired completely
    assert_eq!(pool.active_count(), 0);
    assert_eq!(pool.capacity(), FOOTPRINT_CAP);
}

#[test]
fn puddle_noise_is_deterministic_and_leaves_trailing_damp_footprints() {
    // Verify puddles cover a realistic fraction of flat ground in rain and 0% when dry.
    let mut puddles = 0usize;
    let mut puddle_spot = Vec2::ZERO;
    for ix in 0..40 {
        for iz in 0..40 {
            let xz = Vec2::new(ix as f32 * 1.1, iz as f32 * 1.1);
            assert_eq!(puddle_depth(xz, 0.0), 0.0);
            let d = puddle_depth(xz, 1.0);
            assert!((0.0..=1.0).contains(&d));
            assert_eq!(d, puddle_depth(xz, 1.0), "puddle noise must be deterministic");
            if d > 0.5 {
                puddles += 1;
                puddle_spot = xz;
            }
        }
    }
    assert!(puddles > 100 && puddles < 1500, "puddle count {puddles}/1600");
    assert!(snow_cover(Vec2::new(12.0, 34.0), 1.0) > 0.3);

    // Step in a puddle outdoors, then walk indoors (dry) -> leaves brief trailing wet shoeprints!
    let mut pool = FootprintPool::new();
    let rain_air = Air { rain: 0.9, wet: 1.0, ..Air::default() };
    let (_, first) = pool
        .stamp_step(Vec3::new(puddle_spot.x, 0.2, puddle_spot.y), 0.0, rain_air, true)
        .expect("stepping in puddle leaves wet print");
    assert_eq!(first.kind, FootprintKind::Wet);
    assert_eq!(pool.wet_steps_remaining(), WET_TRAIL_STEPS);

    // Walk inside lobby: leaves WET_TRAIL_STEPS damp prints, then stops.
    for step in 0..WET_TRAIL_STEPS {
        let fp = pool
            .stamp_step(Vec3::new(0.0, 0.2, -(step as f32 + 1.0)), 0.0, Air::default(), false)
            .expect("trailing wet step indoors");
        assert_eq!(fp.1.kind, FootprintKind::Wet);
        assert!((fp.1.max_age - WET_PRINT_LIFE).abs() < 1e-3);
    }
    assert!(
        pool.stamp_step(Vec3::new(0.0, 0.2, -10.0), 0.0, Air::default(), false).is_none(),
        "dry indoor steps after wet trail ends must not leave footprints"
    );
}

#[test]
fn starter_plaza_has_at_least_three_enterable_buildings_bordering_spawn_and_generous_door_reach() {
    let city = City::generate(DEFAULT_SEED);
    let world = city.world();
    let sp = city.spawn(District::Starter);

    let mut near_starter: Vec<(f32, usize)> = city
        .interiors
        .iter()
        .enumerate()
        .filter(|(_, i)| city.buildings[i.building].district == District::Starter)
        .map(|(k, i)| (city.buildings[i.building].center().distance(sp.pos.xz()), k))
        .filter(|(dist, _)| *dist <= 65.0)
        .collect();
    near_starter.sort_by(|a, b| a.0.total_cmp(&b.0));
    println!(
        "Starter spawn at {:.1}; {} enterable buildings within 65 m: {:?}",
        sp.pos,
        near_starter.len(),
        near_starter
    );
    assert!(
        near_starter.len() >= 3,
        "expected >=3 enterable buildings directly bordering Starter Plaza spawn within 65 m, got {:?}",
        near_starter
    );

    // Verify generous 2.8 m door reach and wide facing cone on a Starter Plaza flagship door.
    let flagship = &city.interiors[near_starter[0].1];
    let door_idx = flagship.entries[0];
    let door = city.features.doors[door_idx];
    let roof_door = city.features.doors.iter().find(|d| d.pos.y > 8.0 && (d.pos.xz() - flagship.min.xz().lerp(flagship.max.xz(), 0.5)).length() < 30.0);
    println!("Flagship #0 lobby door={:?} normal={:?} min={:?} max={:?} roof_door={:?}", door.pos, door.normal, flagship.min, flagship.max, roof_door.map(|d| (d.pos, d.normal)));
    let facing_door = yaw_of(-door.normal);
    // At 2.65 m (beyond old 2.3 m limit, inside new 2.8 m limit) and looking 50 deg off-axis:
    let p = PlayerSim::new(door.pos + door.normal * 2.65 + Vec3::Y * 0.05, facing_door + 0.85);
    assert_eq!(
        p.door_at_hand(&world, &city.features),
        Some((door_idx, false)),
        "door prompt should trigger generously at 2.65 m with wide facing cone"
    );
    // Still does NOT trigger from 3.4 m away.
    let far = PlayerSim::new(door.pos + door.normal * 3.4 + Vec3::Y * 0.05, facing_door);
    assert_eq!(far.door_at_hand(&world, &city.features), None);
}

#[test]
fn footprints_align_with_body_facing_when_strafing_or_backing_up() {
    use shared::climate::footprint_facing_yaw;
    let mut pool = FootprintPool::new();
    let snow_air = Air { snow: 1.0, white: 1.0, ..Air::default() };
    let facing = 0.0f32; // Facing North (-Z)
    // Pure East strafe (+X velocity), West strafe (-X velocity), and backward walk (+Z velocity).
    for (label, vel, spin) in [
        ("strafe_east", Vec3::new(8.5, 0.0, 0.0), 0.0f32),
        ("strafe_west", Vec3::new(-8.5, 0.0, 0.0), 0.0f32),
        ("walk_back", Vec3::new(0.0, 0.0, 5.2), 0.0f32),
        ("turned_strafe", Vec3::new(0.0, 0.0, 7.0), 0.04f32),
    ] {
        let mut p = PlayerSim::new(Vec3::new(0.0, 1.0, 0.0), facing);
        p.vel = vel;
        let fy = footprint_facing_yaw(p.yaw, spin);
        let (_, fp1) = pool.stamp_step(p.pos, fy, snow_air, true).expect("first print");
        let (_, fp2) = pool.stamp_step(p.pos, fy, snow_air, true).expect("second print");
        let diff_deg = ((fp1.yaw - (facing + spin) + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI).abs().to_degrees();
        assert!(diff_deg <= 5.0, "{label}: footprint yaw drifted {diff_deg}° from facing yaw");
        // Velocity yaw would be >= 85° off — prove we are NOT using velocity!
        let vel_yaw = f32::atan2(-vel.x, -vel.z);
        let vs_vel = ((fp1.yaw - vel_yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI).abs().to_degrees();
        assert!(vs_vel > 45.0, "{label}: footprint aligned with velocity instead of body facing");
        // Lateral offset alternates left/right perpendicular to body facing.
        assert_ne!(fp1.right_foot, fp2.right_foot);
        let (sin, cos) = fy.sin_cos();
        let right = Vec3::new(cos, 0.0, -sin);
        let sep = (fp2.pos - fp1.pos).dot(right).abs();
        assert!((sep - 0.27).abs() < 0.01, "{label}: expected ~0.27 m lateral separation, got {sep}");
    }
}
