//! Monkey and Speed vaults: what each mode is worth, and that neither leaks into
//! the other.

mod common;
use common::*;
use shared::SIM_DT;
use shared::glam::{Vec2, Vec3};
use shared::interp::lerp_angle;
use shared::movement::*;
use shared::world::Solid;
use std::f32::consts::FRAC_PI_2;

const TOP: f32 = 1.0;

fn rail() -> Solid {
    slab([-30.0, 0.0, -20.4], [30.0, TOP, -20.0])
}

/// Running at a metre-high rail at `speed`, in this mode.
fn approach(mode: VaultMode, speed: f32) -> Lab {
    let mut l = Lab::full_speed(&[runway(400.0), rail()]);
    l.p.vault_mode = mode;
    l.p.pos.z = -20.0 + (0.9 + speed * 0.06);
    l.p.vel = Vec3::NEG_Z * speed;
    l
}

/// Highest the feet get within `secs`.
fn peak(l: &mut Lab, secs: f32) -> f32 {
    let mut top = l.p.pos.y;
    for _ in 0..(secs / SIM_DT) as usize {
        l.tick();
        top = top.max(l.p.pos.y);
    }
    top
}

fn over(l: &mut Lab) {
    l.until(1.0, |p| p.state == MoveState::Vault);
    l.until(1.0, |p| p.state != MoveState::Vault);
}

fn heading(l: &Lab) -> f32 {
    yaw_of(l.p.vel)
}

#[test]
fn the_vault_key_switches_modes_and_says_so() {
    let mut l = Lab::new(&[runway(50.0)], Vec3::new(0.0, 0.05, 0.0));
    assert_eq!((l.p.vault_mode, l.p.vault_control), (VaultMode::Monkey, VaultControl::Toggle), "the defaults");
    let press = |l: &mut Lab| {
        l.log.clear();
        l.input.swap = true;
        l.run(0.3); // held: still one switch
        l.input.swap = false;
        l.tick();
        l.log.iter().filter(|e| matches!(e, MoveEvent::VaultMode(_))).copied().collect::<Vec<_>>()
    };
    assert_eq!(press(&mut l), [MoveEvent::VaultMode(VaultMode::Speed)]);
    assert_eq!(l.p.vault_mode, VaultMode::Speed);
    // It outlives a respawn, and switches back.
    l.p.respawn();
    assert_eq!(l.p.vault_mode, VaultMode::Speed);
    assert_eq!(press(&mut l), [MoveEvent::VaultMode(VaultMode::Monkey)]);
    // With automatic control the key does nothing.
    l.p.vault_control = VaultControl::Auto;
    assert_eq!(press(&mut l), []);
    assert_eq!(l.p.vault_mode, VaultMode::Monkey);
}

#[test]
fn a_monkey_tap_skips_over_with_a_small_nudge() {
    for speed in [4.5, 7.0, 10.7] {
        let mut l = approach(VaultMode::Monkey, speed);
        l.p.vel = Vec3::NEG_Z * speed;
        l.input.wish = Vec2::Y * (speed / 10.7);
        l.until(1.0, |p| p.state == MoveState::Vault);
        let entry = -l.p.vel.z.min(-speed * 0.9);
        l.input.jump = true;
        l.run(0.05);
        l.input.jump = false;
        l.until(1.0, |p| p.state != MoveState::Vault);
        let out = l.p.speed();
        let top = peak(&mut l, 0.5);
        println!("monkey tap at {speed:.1}: out at {out:.1} m/s, feet {top:.2} m up");
        assert!(l.did(Trick::Vault) && !l.did(Trick::MonkeyHop) && !l.did(Trick::SpeedVault), "{:?}", l.tricks());
        assert!(out >= speed * 0.98 && out <= entry.max(7.0) + 1.1, "{speed} -> {out}");
        assert!(top < TOP + 0.15, "a skip, not a jump: {top}");
        assert!(!l.log.contains(&MoveEvent::Jump), "the tap was spent on the vault");
    }
    // From a standstill, facing it, with no direction held at all.
    let mut l = Lab::new(&[runway(60.0), rail()], Vec3::new(0.0, 0.05, -19.4));
    l.tap_jump();
    l.until(0.5, |p| p.pos.z < -20.9);
    assert!(l.did(Trick::Vault) && l.p.pos.y > 0.5);
}

#[test]
fn a_held_monkey_vault_hops_high_off_the_top() {
    let mut plain = Lab::full_speed(&[runway(200.0)]);
    plain.tap_jump();
    let jump = peak(&mut plain, 0.8);
    for speed in [5.0, 10.7, 18.0] {
        let mut l = approach(VaultMode::Monkey, speed);
        l.input.jump = false;
        l.until(1.0, |p| p.state == MoveState::Vault);
        l.input.jump = true;
        l.until(0.5, |p| p.state != MoveState::Vault);
        assert!(l.did(Trick::MonkeyHop) && !l.did(Trick::Vault), "{:?}", l.tricks());
        let (vy, out) = (l.p.vel.y, l.p.speed());
        let top = peak(&mut l, 0.8);
        println!("monkey hop at {speed:.1}: {vy:.1} m/s up, {out:.1} on, feet {top:.2} m (a jump: {jump:.2})");
        assert!(vy > 9.0 && out > speed * 0.95);
        assert!(top > TOP + 2.0 && top > jump * 2.0);
    }
}

#[test]
fn a_monkey_hop_reaches_ledges_a_jump_cannot() {
    // A crate in front of a wall 5 m high.
    let course = [runway(200.0), slab([-3.0, 0.0, -21.0], [3.0, 1.1, -20.0]), slab([-9.0, 0.0, -40.0], [9.0, 5.0, -23.0])];
    let run = |crate_first: bool| {
        let mut l = Lab::full_speed(&course);
        if !crate_first {
            l.p.pos.x = 6.0;
        }
        l.until(2.0, |p| p.pos.z < if crate_first { -19.0 } else { -21.4 });
        l.input.jump = true;
        l.run(1.6);
        l.p.pos.y > 4.9
    };
    assert!(run(true), "off the crate and up");
    // Straight at the wall the climb does it instead; without hands on it, nothing.
    let mut l = Lab::full_speed(&course);
    l.p.pos.x = 6.0;
    l.until(2.0, |p| p.pos.z < -21.4);
    l.tap_jump();
    assert!(peak(&mut l, 1.0) < 4.0);
}

#[test]
fn a_speed_vault_keeps_all_the_speed_and_adds_a_kick() {
    for speed in [6.0, 10.7, 16.0, 24.0, 34.0] {
        // Not touching Up, tapping it, and holding it all come out the same.
        for press in [0.0, 0.05, 1.0] {
            let mut l = approach(VaultMode::Speed, speed);
            l.input.wish = Vec2::Y * (speed / 10.7).min(1.0);
            l.until(1.0, |p| p.state == MoveState::Vault);
            let start = l.p.pos.z;
            let (mut top, mut t, mut out) = (0f32, 0.0, 0.0);
            while l.p.state == MoveState::Vault || t < 0.6 {
                l.input.jump = t < press;
                l.tick();
                t += SIM_DT;
                top = top.max(l.p.pos.y);
                if out == 0.0 && l.p.state != MoveState::Vault {
                    out = l.p.speed();
                }
            }
            println!("speed vault at {speed:.1}, Up {press} s: {out:.1} m/s, feet {top:.2} m, {:.1} m in 0.6 s", start - l.p.pos.z);
            assert!(l.did(Trick::SpeedVault) && !l.did(Trick::Vault) && !l.did(Trick::MonkeyHop), "{:?}", l.tricks());
            assert!(out >= speed + 0.6, "{speed} -> {out}");
            assert!(top < TOP + 0.15, "it must stay low: {top}");
            // And it does not hang on the obstacle on the way.
            assert!(start - l.p.pos.z > speed * 0.6 * 0.80, "stalled at {speed}");
        }
    }
}

#[test]
fn monkey_goes_up_where_speed_goes_on() {
    let run = |mode| {
        let mut l = approach(mode, 14.0);
        l.until(1.0, |p| p.state == MoveState::Vault);
        l.input.jump = true;
        l.until(1.0, |p| p.state != MoveState::Vault);
        l.input.jump = false;
        let v = l.p.vel;
        (v.y, l.p.speed(), peak(&mut l, 0.8))
    };
    let ((mup, mout, mtop), (sup, sout, stop)) = (run(VaultMode::Monkey), run(VaultMode::Speed));
    println!("monkey: {mup:.1} up, {mout:.1} on, {mtop:.2} m; speed: {sup:.1} up, {sout:.1} on, {stop:.2} m");
    assert!(mup > 9.0 && sup <= 0.01, "only monkey pops");
    assert!(sout > mout + 1.5 && mtop > stop + 2.0);
}

#[test]
fn a_speed_vault_turns_momentum_toward_the_view() {
    for turn in [0.6f32, -1.0, FRAC_PI_2] {
        for keys in [Vec2::ZERO, Vec2::Y] {
            let mut l = approach(VaultMode::Speed, 18.0);
            over(&mut l);
            let speed = l.p.speed();
            l.input.wish = keys;
            l.input.yaw = turn;
            // Smoothly: no tick turns by more than a few degrees.
            let mut last = heading(&l);
            for _ in 0..(0.42 / SIM_DT) as usize {
                l.tick();
                let now = heading(&l);
                assert!((lerp_angle(last, now, 1.0) - last).abs() < 0.09, "jerked round");
                last = now;
            }
            println!("looked {:.0} degrees away: moving at {:.0}, {speed:.1} -> {:.1} m/s", turn.to_degrees(), heading(&l).to_degrees(), l.p.speed());
            assert!((heading(&l) - turn).abs() < 0.05, "{} instead of {turn}", heading(&l));
            assert!(l.p.speed() > speed * 0.99, "turning cost speed: {speed} -> {}", l.p.speed());
        }
    }
    // Only for a moment, and only this vault.
    let turned = |mode: VaultMode, wait: f32| {
        let mut l = approach(mode, 18.0);
        // A long drop beyond the rail, to stay in the air.
        l.world = shared::BoxWorld::new(&[slab([-30.0, -2.0, -20.4], [30.0, 0.0, 10.0]), rail()]);
        over(&mut l);
        l.input.wish = Vec2::ZERO;
        l.run(wait);
        l.input.yaw = FRAC_PI_2;
        l.run(0.3);
        heading(&l)
    };
    assert!(turned(VaultMode::Speed, 0.0) > 1.4);
    assert_eq!(turned(VaultMode::Speed, 0.5), 0.0, "the moment has passed");
    assert_eq!(turned(VaultMode::Monkey, 0.0), 0.0);
}

#[test]
fn a_speed_vault_drops_straight_into_a_slide() {
    for speed in [10.7, 18.0, 27.0] {
        let mut l = approach(VaultMode::Speed, speed);
        l.until(1.0, |p| p.state == MoveState::Vault);
        l.input.yaw = 0.5;
        l.input.down = true;
        l.until(1.2, |p| p.state == MoveState::Slide);
        let sliding = l.p.speed();
        l.run(0.6);
        println!("{speed:.1} m/s, over, sliding at {sliding:.1}, 0.6 s later {:.1}", l.p.speed());
        assert!(sliding > speed + 1.5, "{speed} -> {sliding}");
        assert!(l.p.state == MoveState::Slide && l.p.speed() > speed * 0.98, "the slide died: {}", l.p.speed());
        assert!((heading(&l) - 0.5).abs() < 0.15, "and it goes where the view does: {}", heading(&l));
    }
}

#[test]
fn a_speed_vault_flows_into_an_edge_jump() {
    // The roof ends right behind the rail.
    let course = [slab([-30.0, -2.0, -21.2], [30.0, 0.0, 10.0]), rail()];
    let mut l = approach(VaultMode::Speed, 17.0);
    l.world = shared::BoxWorld::new(&course);
    l.until(1.0, |p| p.state == MoveState::Vault);
    l.run(0.13); // past the press that belongs to the vault
    l.input.jump = true;
    l.until(0.4, |p| p.vel.y > 7.0);
    println!("edge jump at {:.1} m/s, {:.1} up", l.p.speed(), l.p.vel.y);
    assert!(l.p.speed() >= 17.0 && l.p.pos.y > TOP - 0.2);
}

#[test]
fn auto_reads_the_mode_from_the_press() {
    let run = |speed: f32, press: std::ops::Range<f32>| {
        let mut l = approach(VaultMode::Monkey, speed);
        l.p.vault_control = VaultControl::Auto;
        l.input.wish = Vec2::Y * (speed / 10.7).min(1.0);
        l.until(1.0, |p| p.state == MoveState::Vault);
        let mut t = 0.0;
        while l.p.state == MoveState::Vault {
            l.input.jump = press.contains(&t);
            l.tick();
            t += SIM_DT;
        }
        l
    };
    assert!(run(14.0, 0.0..9.0).did(Trick::MonkeyHop), "held is Monkey");
    assert!(run(14.0, 0.0..0.05).did(Trick::SpeedVault), "a tap at speed is Speed");
    assert!(run(14.0, 9.0..9.0).did(Trick::SpeedVault), "so is just running into it");
    assert!(run(5.0, 0.0..0.05).did(Trick::Vault), "a tap at a jog is a skip");
    // Whatever was chosen, the redirect only comes with Speed.
    let mut l = run(14.0, 0.0..0.05);
    l.input.yaw = 1.0;
    l.run(0.4);
    assert!((heading(&l) - 1.0).abs() < 0.05);
}

#[test]
fn springboards_belong_to_monkey_mode() {
    // Jump at a box 1.9 m high with Up held, in each mode.
    let run = |mode| {
        let mut l = Lab::full_speed(&[runway(200.0), slab([-5.0, 0.0, -24.0], [5.0, 1.9, -20.0])]);
        l.p.vault_mode = mode;
        l.until(3.0, |p| p.pos.z < -16.6);
        l.input.jump = true;
        l.tick();
        let top = peak(&mut l, 1.0);
        (l.did(Trick::Springboard), top)
    };
    let ((monkey, high), (speed, low)) = (run(VaultMode::Monkey), run(VaultMode::Speed));
    println!("onto a box: monkey {high:.1} m, speed {low:.1} m");
    assert!(monkey && high > 4.3);
    assert!(!speed && low < 2.2, "Speed mode never pops up");
}
