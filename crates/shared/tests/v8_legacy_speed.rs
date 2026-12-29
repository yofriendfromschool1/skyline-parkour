//! V8 Milestone 1: OG PARKOUR Legacy speed, raised edge-jump & dash caps,
//! fast ledge double-dashes, higher Mag Jump, and Wingsuit anti-cheese / anti-spam.

mod common;
use common::*;
use shared::glam::{Vec2, Vec3};
use shared::loadout::*;
use shared::movement::*;
use shared::world::Solid;
use std::f32::consts::{FRAC_PI_2, PI};

fn flat(v: Vec3) -> f32 {
    Vec3::new(v.x, 0.0, v.z).length()
}

fn floor() -> Solid {
    slab([-400.0, -2.0, -400.0], [400.0, 0.0, 400.0])
}

/// Run off the end of a roof at `speed`, jumping right at the edge.
fn off_roof(speed: f32, uncapped: bool, mode: VaultMode) -> Lab {
    let roof = slab([-20.0, 20.0, -60.0], [20.0, 40.0, 30.0]);
    let mut l = Lab::new(&[roof], Vec3::new(0.0, 40.05, 0.0));
    if uncapped {
        l.p.loadout.back = BackGear::Uncapper;
        l.tick();
        l.p.uncapped = true;
    }
    l.p.vault_mode = mode;
    l.p.pos.z = -59.6;
    l.p.vel = Vec3::new(0.0, 0.0, -speed);
    l.forward();
    l.log.clear();
    l.input.jump = true;
    l.tick();
    l.input.jump = false;
    l
}

// --- 1. Edge Jump Cap lifted ------------------------------------------------------

#[test]
fn edge_jump_scales_past_18_7_and_hits_legacy_ceiling_smoothly() {
    let tune = Tuning::default();
    assert!(tune.edge_cap >= 36.0 && tune.edge_cap <= 42.0, "edge_cap {}", tune.edge_cap);

    // V11a 1:1 Legacy curve:
    // - Plain run (~10.7 m/s) gives a modest bump (~1.22x-1.30x, ~13-14 m/s, NOT a rocket launch!).
    let run = off_roof(10.7, false, VaultMode::Monkey);
    assert!(run.did(Trick::EdgeJump));
    let run_mult = run.p.speed() / 10.7;
    assert!((1.22..=1.30).contains(&run_mult), "run edge jump mult {run_mult:.3} ({:.2} m/s)", run.p.speed());

    // Dash momentum (14, 18, 21 m/s) scales smoothly up toward 1.75x and NEVER clamps at 18.7 m/s!
    let mut prev = run.p.speed();
    for (speed, min_mult) in [(14.0f32, 1.35), (18.0, 1.62), (21.0, 1.72)] {
        let l = off_roof(speed, false, VaultMode::Speed);
        assert!(l.did(Trick::EdgeJump), "{speed}: {:?}", l.tricks());
        let out = l.p.speed();
        assert!(out / speed >= min_mult && out / speed <= 1.78, "{speed} -> {out} ({:.3}x)", out / speed);
        assert!(out > prev + 4.0, "monotonically scaling: {prev} -> {out}");
        prev = out;
    }

    // Above the 38 m/s knee, smooth diminishing returns still climb past 40 m/s!
    let high = off_roof(24.0, false, VaultMode::Speed).p.speed();
    let faster = off_roof(32.0, false, VaultMode::Speed).p.speed();
    assert!(high > 39.5 && high < 43.0, "24 m/s edge jump: {high}");
    assert!(faster > high + 2.0 && faster < 48.0, "32 m/s edge jump: {faster}");

    // Uncapper lifts even the diminishing-returns ceiling (pure 1.75x).
    let uncapped = off_roof(32.0, true, VaultMode::Speed).p.speed();
    assert!((uncapped - 32.0 * 1.75).abs() < 0.5, "uncapped 32 -> {uncapped}");
}

// --- 2. Overall Dash & Chain Speed Caps + Ledge Double-Dashes --------------------

#[test]
fn dash_and_chain_caps_reach_legacy_high_speeds() {
    let tune = Tuning::default();
    assert!((tune.speed_limit - 65.0).abs() < 0.1, "hard gear cap {}", tune.speed_limit);

    // Chaining charged dashes smoothly reaches 38-48+ m/s without collapsing at 25 m/s.
    let mut v = 14.0;
    for _ in 0..5 {
        v = kick(&tune, v, tune.dash_charged + tune.dash_double);
    }
    assert!((42.0..=62.0).contains(&v), "5 chained double dashes reached {v:.1} m/s");

    // Hard cap is 65 m/s normally for gear pushes, infinite with Uncapper.
    let mut l = midair(&[], Vec3::ZERO, Vec3::NEG_Z * 56.0);
    l.p.loadout.left = LeftGear::Pulse;
    l.input.left = true;
    l.tick();
    assert!(l.p.speed() > 64.0 && l.p.speed() <= 65.5, "pulse at 56 -> {}", l.p.speed());

    let mut u = midair(&[], Vec3::ZERO, Vec3::NEG_Z * 80.0);
    u.p.loadout = Loadout { left: LeftGear::Pulse, back: BackGear::Uncapper, ..Default::default() };
    u.tick();
    u.p.uncapped = true;
    u.p.vel = Vec3::NEG_Z * 80.0;
    u.input.left = true;
    u.tick();
    assert!(u.p.speed() > 92.0, "uncapped pulse at 80 -> {}", u.p.speed());
}

#[test]
fn ledge_double_dash_into_speed_vault_and_edge_jump_is_blistering_fast() {
    // Roof from x = -40..0 at y = 40, then open canyon at x < -40 so we can edge-jump off the far rim.
    let roof = slab([-26.0, 0.0, -200.0], [0.0, 40.0, 200.0]);
    let mut l = Lab::new(&[roof], Vec3::new(-0.8, 40.05, 0.0));
    l.run(0.2);
    l.p.vault_mode = VaultMode::Speed;

    // 1. Dropdown over the +X edge
    l.input.down = true;
    l.tick();
    l.input.down = false;
    l.until(1.0, |p| p.state == MoveState::Dropdown && p.pos.y < 38.9);

    // 2. Charged SLJ along wall -> left wallrun -> 180 quickturn -> right wallrun -> DoubleWallrunDash
    l.input.wish = Vec2::Y;
    l.input.charge = true;
    l.input.jump = true;
    l.until(0.2, |p| p.events.iter().any(|e| matches!(e, MoveEvent::Trick(Trick::Slj))) || p.flow.chain >= 2);
    (l.input.charge, l.input.jump) = (false, false);
    assert!(l.did(Trick::Slj));

    l.input.yaw = 0.12;
    l.run(0.05);
    l.input.jump = true;
    l.until(0.5, |p| p.state == MoveState::WallrunL);
    l.input.jump = false;
    l.input.yaw = 0.0;
    l.run(0.06);

    // Quickturn 180 onto other arm!
    l.input.yaw = PI;
    l.input.quickturn = true;
    l.tick();
    l.input.quickturn = false;
    assert_eq!(l.p.state, MoveState::WallrunR);
    l.run(0.05);
    l.tap_jump();
    let double_dash_speed = flat(l.p.vel);
    assert!(l.did(Trick::DoubleWallrunDash), "{:?}", l.tricks());
    // Must be genuinely fast (well above V7's ~19-21 m/s).
    assert!(double_dash_speed > 24.5, "ledge double-dash speed was only {double_dash_speed:.1} m/s");

    // 3. Turn back over the roof edge into a Speed Vault (DropdownDash) without losing momentum.
    l.input.yaw = PI - 0.55;
    l.run(0.10);
    l.input.jump = true;
    l.until(0.5, |p| p.state == MoveState::Vault);
    l.input.jump = false;
    assert!(l.did(Trick::DropdownDash), "{:?}", l.tricks());
    let vault_speed = flat(l.p.vel);
    assert!(vault_speed >= double_dash_speed - 0.5, "vault lost speed: {double_dash_speed:.1} -> {vault_speed:.1}");

    // 4. Carry that momentum across the roof in a slide, then Edge Jump off the far rim!
    l.input.yaw = FRAC_PI_2; // straight toward -X far edge
    l.until(0.6, |p| p.state != MoveState::Vault);
    l.input.down = true;
    l.until(0.5, |p| p.state == MoveState::Slide);
    l.until(1.5, |p| p.pos.x < -25.4);
    l.input.down = false;
    l.input.jump = true;
    l.tick();
    l.input.jump = false;
    assert!(l.did(Trick::EdgeJump), "{:?} at {}", l.tricks(), l.p.pos);
    let edge_speed = flat(l.p.vel);
    println!("ledge double-dash {double_dash_speed:.1} -> vault {vault_speed:.1} -> far edge jump {edge_speed:.1} m/s");
    assert!(edge_speed > 36.0, "chained edge jump should exceed 36 m/s, got {edge_speed:.1}");
}

// --- 3. Higher Mag Jump (preserving V7 tight wall proximity) ---------------------

#[test]
fn mag_jump_gains_unmistakable_vertical_height_while_staying_close_to_wall() {
    let wall = slab([1.6, -200.0, -400.0], [6.0, 200.0, 100.0]);
    let mut l = midair(&[wall], Vec3::new(0.75, 0.0, 0.0), Vec3::Y * 2.0);
    l.p.loadout.left = LeftGear::MagRail;
    // Back to wall -> straight-up SLJ -> look up and fire Mag Rail = Mag Jump!
    l.input.yaw = FRAC_PI_2;
    l.input.pitch = 0.85;
    l.input.charge = true;
    l.tap_jump();
    l.input.charge = false;
    assert!(l.did(Trick::Slj));
    let start_y = l.p.pos.y;
    l.run(0.08);
    l.input.left = true;
    l.tick();
    l.input.left = false;
    assert!(l.did(Trick::MagJump), "{:?}", l.tricks());
    let launch_vy = l.p.vel.y;
    assert!(launch_vy >= 19.5, "upward Mag Jump vy should be >= 19.5 m/s, got {launch_vy:.1}");

    let mut peak = start_y;
    let mut max_gap = 0.0f32;
    for _ in 0..180 {
        l.tick();
        peak = peak.max(l.p.pos.y);
        if l.p.vel.y > 0.0 {
            max_gap = max_gap.max(1.6 - l.p.pos.x - 0.35);
        }
    }
    let gained = peak - start_y;
    println!("Mag Jump: launch vy {launch_vy:.1} m/s, height gained {gained:.1} m, max wall gap {max_gap:.2} m");
    assert!(gained >= 10.5, "Mag Jump should gain >= 10.5 m vertical height, got {gained:.1} m");
    // Preserves tight wall proximity on upward bounce.
    assert!(max_gap < 3.9, "Mag Jump drifted too far from wall: {max_gap:.2} m");
}

// --- 4. Wingsuit Fall-Cheese & Anti-Spam -----------------------------------------

#[test]
fn wingsuit_open_at_last_10m_from_80m_and_150m_still_kills_you() {
    for height in [80.0f32, 150.0] {
        let mut l = Lab::new(&[floor()], Vec3::new(0.0, 0.05, 0.0));
        l.p.loadout.back = BackGear::Wingsuit;
        l.p.teleport(Vec3::Y * height, 0.0);
        l.p.vel = Vec3::new(0.0, 0.0, -3.0);
        l.log.clear();

        // Freefall until only 10 m remain above concrete.
        l.until(12.0, |p| p.pos.y <= 10.0);
        let fuel_before = l.p.back_charge(&l.tune);
        let vy_before = -l.p.vel.y;
        assert!(vy_before > 38.0, "should be falling lethally from {height} m, vy={vy_before}");

        // Pop Wingsuit and pull straight up!
        l.input.pitch = 1.0;
        l.input.back = true;
        l.tick();
        l.input.back = false;

        let fuel_after = l.p.back_charge(&l.tune);
        assert!(fuel_before - fuel_after > 0.25, "fast-fall deploy must burn a large stamina chunk: {fuel_before:.2} -> {fuel_after:.2}");
        // Cannot instantaneously zero downward speed in 1 frame.
        assert!(l.p.vel.y < -35.0, "1-frame pull-up exploit! vel={}", l.p.vel);

        l.until(4.0, |p| p.grounded || p.state == MoveState::Dead);
        l.run(0.3);
        assert!(
            l.log.contains(&MoveEvent::Died),
            "popping Wingsuit at 10 m AGL from {height} m must still kill! health={} state={:?} vel={}",
            l.p.health,
            l.p.state,
            l.p.vel
        );
    }
}

#[test]
fn wingsuit_spam_drains_stamina_fast_and_cannot_cheese_lethal_drop() {
    for height in [80.0f32, 150.0] {
        let mut l = Lab::new(&[floor()], Vec3::new(0.0, 0.05, 0.0));
        l.p.loadout.back = BackGear::Wingsuit;
        l.p.teleport(Vec3::Y * height, 0.0);
        l.p.vel = Vec3::new(0.0, 0.0, -2.0);
        l.log.clear();

        // Wait until falling fast (>20 m/s), then spam R open/close rapidly every 0.15 s
        // while looking up, trying to stall or reset fall speed.
        l.until(6.0, |p| p.vel.y < -22.0);
        let mut denies = 0usize;
        let mut k = 0usize;
        while !l.p.grounded && l.p.state != MoveState::Dead && k < 1200 {
            l.input.pitch = 0.8;
            // Spam toggle every 18 ticks (0.15 s)
            l.input.back = k.is_multiple_of(18);
            let before_events = l.log.len();
            l.tick();
            denies += l.log[before_events..].iter().filter(|e| **e == MoveEvent::GearDenied).count();
            k += 1;
        }
        l.run(0.3);
        let fuel_left = l.p.back_charge(&l.tune);
        println!("spam from {height} m: denies={denies}, fuel_left={fuel_left:.2}, health={}, dead={}", l.p.health, l.log.contains(&MoveEvent::Died));
        assert!(denies >= 1, "redeploy cooldown must reject rapid R spam from {height} m");
        assert!(
            l.log.contains(&MoveEvent::Died) || l.p.health < 40.0,
            "spamming R from {height} m must NOT cheese the drop cleanly! health={} fuel={fuel_left:.2}",
            l.p.health
        );
    }
}

#[test]
fn wingsuit_opened_early_and_flared_smoothly_lands_safely() {
    // 80 m: open immediately at top and glide/flare down.
    // 150 m: freefall into the drop, then open EARLY at 65 m AGL (paying velocity open cost)
    // and pull smoothly out of the dive with room to flare before concrete!
    for (height, open_y, dive_pitch, flare_y) in [(80.0f32, 80.0f32, -0.58f32, 28.0f32), (150.0, 56.0, 0.35, 56.0)] {
        let mut l = Lab::new(&[floor()], Vec3::new(0.0, 0.05, 0.0));
        l.p.loadout.back = BackGear::Wingsuit;
        l.p.teleport(Vec3::Y * height, 0.0);
        l.p.vel = Vec3::new(0.0, -6.0, -16.0);
        l.log.clear();

        l.input = MoveInput { wish: Vec2::Y, pitch: dive_pitch, ..Default::default() };
        if open_y < height {
            l.until(6.0, |p| p.pos.y <= open_y);
        }
        l.input.back = true;
        l.tick();
        l.input.back = false;
        assert_eq!(l.p.state, MoveState::Wingsuit, "height {height} failed to deploy at y={:.1}", l.p.pos.y);

        // Glide cleanly and flare smoothly into a shallow touchdown (never climbing back into the sky).
        for _ in 0..4000 {
            if l.p.pos.y < flare_y {
                l.input.pitch = if l.p.vel.y < -4.5 {
                    0.38
                } else if l.p.pos.y > 12.0 {
                    -0.30
                } else {
                    -0.10
                };
            }
            l.tick();
            if l.p.grounded || l.p.state == MoveState::Dead {
                break;
            }
        }
        l.run(0.3);
        println!("early wingsuit from {height} m: pos={:.1} vel={:.1} health={} state={:?} fuel={:.2}", l.p.pos, l.p.vel, l.p.health, l.p.state, l.p.back_charge(&l.tune));
        assert!(
            l.p.grounded && l.p.health == 100.0 && !l.log.contains(&MoveEvent::Died),
            "early wingsuit open & smooth flare from {height} m should land safely: health={} state={:?} fuel={:.2}",
            l.p.health,
            l.p.state,
            l.p.back_charge(&l.tune)
        );
    }
}
