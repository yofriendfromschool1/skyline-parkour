//! Under the glider: a level view, charges that push it on, and a way down.

mod common;
use common::*;
use shared::glam::Vec3;
use shared::loadout::BackGear;
use shared::movement::*;

fn flying(back: BackGear, vel: Vec3) -> Lab {
    let mut l = midair(&[], Vec3::ZERO, vel);
    l.p.loadout.back = back;
    l.input.back = true;
    l.tick();
    l.input.back = false;
    l.tick();
    assert!(l.p.flying(), "{:?}", l.log);
    l
}

#[test]
fn the_horizon_stays_level_however_hard_the_turn() {
    let mut l = flying(BackGear::Glider, Vec3::new(0.0, -2.0, -16.0));
    let mut turned = 0f32;
    for k in 0..360 {
        // Hard left for a second, then hard right.
        l.input.yaw += if k < 120 { 0.03 } else { -0.03 };
        l.tick();
        let right = Vec3::new(l.p.yaw.cos(), 0.0, -l.p.yaw.sin());
        let side = l.p.vel.dot(right);
        turned = turned.max(side.abs());
        assert_eq!(view_lean(l.p.state, side), 0.0);
    }
    assert!(turned > 6.0, "that was no hard turn: {turned}");
    assert_ne!(view_lean(MoveState::Air, 5.0), 0.0, "elsewhere the view still leans");
}

#[test]
fn charge_throws_the_glider_forward_and_then_has_to_come_back() {
    let mut l = flying(BackGear::Glider, Vec3::new(0.0, -2.0, -12.0));
    l.run(2.0);
    let before = l.p.speed();
    l.input.charge = true;
    l.tick();
    l.input.charge = false;
    println!("glide burst {before:.1} -> {:.1} m/s", l.p.speed());
    assert!(l.did(Trick::GlideBoost) && l.p.speed() > before + 6.0 && l.p.state == MoveState::Glide);
    // It holds for a while, and hammering the key adds nothing.
    let fast = l.p.speed();
    for _ in 0..10 {
        l.input.charge = true;
        l.tick();
        l.input.charge = false;
        l.run(0.1);
    }
    assert!(l.p.speed() > fast * 0.97 && l.p.speed() < fast + 0.5, "{fast} -> {}", l.p.speed());
    assert_eq!(l.tricks().iter().filter(|t| **t == Trick::GlideBoost).count(), 1);
    // The bar shows the wait, and afterwards it works again.
    assert!(l.p.charge_bar(&l.tune).1 < 1.0);
    l.run(1.5);
    l.input.charge = true;
    l.tick();
    assert_eq!(l.tricks().iter().filter(|t| **t == Trick::GlideBoost).count(), 2);
}

#[test]
fn charge_then_crouch_folds_the_glider_into_a_downshift() {
    for back in [BackGear::Glider, BackGear::Wingsuit] {
        for (mode, down) in [(DownshiftMode::Legacy, 23.9), (DownshiftMode::New, 17.9)] {
            // Any gap within the charge, both at once included, and never a tick late.
            for gap in 0..55 {
                let mut l = flying(back, Vec3::new(0.0, -2.0, -14.0));
                l.p.downshift_mode = mode;
                l.run(0.3);
                l.input.charge = true;
                if gap > 0 {
                    l.tick();
                    l.input.charge = false;
                    for _ in 1..gap {
                        l.tick();
                    }
                }
                l.input.crouch = true;
                l.tick();
                assert_eq!(l.p.state, MoveState::Downshift, "{back:?} {mode:?}, {gap} ticks apart");
                assert!(l.p.vel.y <= -down, "{}", l.p.vel);
            }
        }
    }
    // Without the charge, Crouch is just Crouch.
    let mut l = flying(BackGear::Glider, Vec3::new(0.0, -2.0, -14.0));
    l.input.crouch = true;
    l.run(0.1);
    assert_eq!(l.p.state, MoveState::Glide);
}

#[test]
fn a_denied_downshift_leaves_the_glider_open() {
    let mut l = flying(BackGear::Glider, Vec3::new(0.0, -2.0, -14.0));
    l.p.downshift_boots = true;
    (l.input.charge, l.input.crouch) = (true, true);
    l.tick();
    assert!(l.p.state == MoveState::Glide && l.log.contains(&MoveEvent::Denied(Denied::Downshift)));
}

#[test]
fn a_charged_jump_carries_its_speed_into_the_glide() {
    let mut l = Lab::full_speed(&[runway(20.0)]);
    l.p.loadout.back = BackGear::Glider;
    l.until(3.0, |p| p.pos.z < -19.2);
    (l.input.charge, l.input.jump) = (true, true);
    l.tick();
    (l.input.charge, l.input.jump) = (false, false);
    assert!(l.did(Trick::LongJump), "{:?}", l.tricks());
    let jump = l.p.speed();
    l.run(0.15);
    l.input.back = true;
    l.tick();
    l.input.back = false;
    l.run(1.2);
    println!("long jump {jump:.1} m/s, {:.1} after 1.2 s of gliding", l.p.speed());
    assert!(l.p.state == MoveState::Glide && l.p.speed() > jump * 0.98, "{jump} -> {}", l.p.speed());
}

#[test]
fn flying_keeps_the_combo_alive() {
    for back in [BackGear::Glider, BackGear::Wingsuit] {
        let mut l = flying(back, Vec3::new(0.0, -4.0, -18.0));
        for _ in 0..4 {
            l.p.flow.add(Trick::LongJump, 1.0);
        }
        let chain = l.p.flow.chain;
        l.run(5.0);
        assert!(l.p.flying() && l.p.flow.chain >= chain, "{back:?}: {:?}", l.p.flow);
    }
}
