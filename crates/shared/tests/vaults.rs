//! Monkey and Speed vaults: that neither happens without a press, what each is worth,
//! and that neither leaks into the other.

mod common;
use common::*;
use shared::SIM_DT;
use shared::glam::{Vec2, Vec3};
use shared::interp::lerp_angle;
use shared::loadout::Glove;
use shared::movement::*;
use shared::world::Solid;
use std::f32::consts::FRAC_PI_2;

const TOP: f32 = 1.0;

fn rail() -> Solid {
    slab([-30.0, 0.0, -20.4], [30.0, TOP, -20.0])
}

/// Running at a metre-high rail at `speed`, in this mode, with Up tapped on the way.
fn approach(mode: VaultMode, speed: f32) -> Lab {
    let mut l = Lab::full_speed(&[runway(400.0), rail()]);
    l.p.vault_mode = mode;
    l.p.pos.z = -20.0 + (0.9 + speed * 0.13);
    l.p.vel = Vec3::NEG_Z * speed;
    if speed > 11.0 {
        // Faster than legs run only straight out of the air.
        (l.p.pos.y, l.p.vel.y) = (0.35, -1.0);
        (l.p.grounded, l.p.state) = (false, MoveState::Air);
    }
    l.vaults = true;
    l
}

/// The same, with Up pressed at the rail and held for `hold` seconds from there.
fn press(mode: VaultMode, control: VaultControl, speed: f32, hold: f32) -> Lab {
    let mut l = approach(mode, speed);
    l.vaults = false;
    l.p.vault_control = control;
    l.input.wish = Vec2::Y * (speed / 10.7).min(1.0);
    let tune = l.tune;
    while !l.p.vault_ahead(&l.world, &tune) {
        l.tick();
    }
    l.log.clear();
    l.input.jump = true;
    l.run(hold);
    l.input.jump = false;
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
fn nothing_vaults_without_a_press() {
    let low = |h: f32| [runway(400.0), slab([-30.0, 0.0, -20.4], [30.0, h, -20.0])];
    for mode in VaultMode::ALL {
        for control in VaultControl::ALL {
            for glove in [Glove::Runner, Glove::VaultHook] {
                for h in [0.6, 0.9, 1.3, 1.9] {
                    for speed in [4.0, 10.7, 25.0] {
                        // On foot and out of a slide, straight into it.
                        for down in [false, true] {
                            let mut l = Lab::full_speed(&low(h));
                            (l.p.vault_mode, l.p.vault_control, l.p.loadout.glove) = (mode, control, glove);
                            l.p.pos.z = -14.0;
                            l.p.vel = Vec3::NEG_Z * speed;
                            l.input.down = down;
                            for _ in 0..240 {
                                l.tick();
                                assert!(!matches!(l.p.state, MoveState::Vault | MoveState::Mantle), "{mode:?} {glove:?} over {h} m at {speed}");
                            }
                            assert!(l.p.pos.z > -20.0 && l.p.pos.y < 0.1 && l.p.speed() < 0.5, "not a clean stop at {h} m, {speed} m/s, sliding {down}: {} {} {:?}", l.p.pos, l.p.vel, l.log);
                        }
                    }
                    // And in the air, coming down in front of it.
                    let mut l = Lab::new(&low(h), Vec3::new(0.0, 0.05, 0.0));
                    (l.p.vault_mode, l.p.vault_control, l.p.loadout.glove) = (mode, control, glove);
                    l.p.teleport(Vec3::new(0.0, h + 0.4, -17.6), 0.0);
                    l.p.vel = Vec3::new(0.0, -2.0, -8.0);
                    l.forward().run(1.5);
                    assert!(l.p.pos.z > -20.0 && l.p.pos.y < 0.1 && l.tricks().is_empty(), "{:?} at {}", l.tricks(), l.p.pos);
                }
            }
        }
    }
    // The same rail with one press.
    assert!(press(VaultMode::Monkey, VaultControl::Toggle, 10.7, 0.03).p.state == MoveState::Vault);
}

#[test]
fn a_press_counts_a_little_early_and_no_more() {
    // Up tapped this long before the body would touch the rail.
    let vaulted = |glove: Glove, early: f32| {
        let mut l = approach(VaultMode::Speed, 10.7);
        l.vaults = false;
        l.p.loadout.glove = glove;
        // In the air already, so that a press can do nothing else.
        l.p.teleport(Vec3::new(0.0, 3.3, -20.0 + 0.35 + 10.7 * 0.6), 0.0);
        l.p.vel = Vec3::new(0.0, 0.0, -10.7);
        l.run(0.6 - early);
        l.tap_jump();
        l.run(0.4);
        l.did(Trick::SpeedVault) || l.did(Trick::SpringVault)
    };
    let limit = |glove| (1..60).map(|k| k as f32 * 0.01).take_while(|e| vaulted(glove, *e)).last().unwrap_or(0.0);
    let (plain, hook) = (limit(Glove::Runner), limit(Glove::VaultHook));
    println!("Up counts {plain:.2} s early, {hook:.2} s with the vault hook");
    assert!((0.17..=0.22).contains(&plain) && (0.45..=0.56).contains(&hook));
}

#[test]
fn a_monkey_tap_hops_over() {
    for speed in [4.5, 7.0, 10.7, 18.0] {
        let mut l = press(VaultMode::Monkey, VaultControl::Toggle, speed, 0.07);
        l.until(1.0, |p| p.state != MoveState::Vault);
        let (up, out) = (l.p.vel.y, l.p.speed());
        let top = peak(&mut l, 0.6);
        println!("monkey tap at {speed:.1}: {up:.1} up, {out:.1} on, feet {top:.2} m up");
        assert!(l.did(Trick::Vault) && !l.did(Trick::MonkeyHop) && !l.did(Trick::SpeedVault), "{:?}", l.tricks());
        assert!((5.5..=6.5).contains(&up), "{up}");
        assert!(out >= speed * 0.98 && out <= speed.max(5.0) + 1.0, "{speed} -> {out}");
        assert!(top > TOP + 0.6 && top < TOP + 1.1, "{top}");
        assert!(!l.log.contains(&MoveEvent::Jump), "the tap was spent on the vault");
    }
    // From a standstill, facing it, with no direction held at all.
    let mut l = Lab::new(&[runway(60.0), rail()], Vec3::new(0.0, 0.05, -19.4));
    l.tap_jump();
    l.until(0.5, |p| p.pos.z < -20.9);
    assert!(l.did(Trick::Vault) && l.p.pos.y > 0.5);
    // Under a pipe there is no room for a hop: through, without a bump.
    let mut l = Lab::full_speed(&[runway(400.0), rail(), slab([-30.0, 2.1, -20.6], [30.0, 2.5, -19.8])]);
    l.vaults = true;
    l.until(3.0, |p| p.pos.z < -22.0);
    assert!(l.did(Trick::Vault) && l.p.speed() > 9.5, "{:?} {}", l.tricks(), l.p.speed());
}

#[test]
fn a_held_monkey_vault_hops_high_off_the_top() {
    let mut plain = Lab::full_speed(&[runway(200.0)]);
    plain.tap_jump();
    let jump = peak(&mut plain, 0.8);
    for speed in [5.0, 10.7, 18.0, 30.0] {
        let hop = |hold: f32| {
            let mut l = press(VaultMode::Monkey, VaultControl::Toggle, speed, hold);
            let mut up = 0f32;
            let mut top = 0f32;
            let mut on = 0f32;
            for _ in 0..110 {
                l.tick();
                up = up.max(l.p.vel.y);
                top = top.max(l.p.pos.y);
                on = if l.p.grounded { on } else { l.p.speed() };
            }
            (l, up, top, on)
        };
        let (tap, _, low, _) = hop(0.07);
        let (held, up, high, on) = hop(0.16);
        println!("at {speed:.1}: tapped {low:.2} m, held {high:.2} m ({up:.1} m/s up); a jump: {jump:.2}");
        assert!(tap.did(Trick::Vault) && !tap.did(Trick::MonkeyHop), "{:?}", tap.tricks());
        assert!(held.did(Trick::MonkeyHop) && !held.did(Trick::Vault), "{:?}", held.tricks());
        assert!((9.0..=22.0).contains(&up), "{up}");
        assert!(high > low + 1.2 && high > TOP + 2.0 && high > jump * 2.0);
        assert!(on > speed * 0.95);
        // Held for longer is no higher still.
        assert!((hop(0.5).2 - high).abs() < 0.2);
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
fn a_speed_vault_keeps_all_the_speed_and_stays_flat() {
    for speed in [6.0, 10.7, 16.0, 24.0, 34.0] {
        // A tap and a hold come out the same.
        for hold in [0.05, 0.6] {
            let mut l = press(VaultMode::Speed, VaultControl::Toggle, speed, 0.0);
            let start = l.p.pos.z;
            let (mut top, mut t, mut out, mut up) = (0f32, 0.0, 0.0, 0f32);
            l.input.jump = true;
            while l.p.state == MoveState::Vault || t < 0.6 {
                l.input.jump = t < hold;
                l.tick();
                t += SIM_DT;
                top = top.max(l.p.pos.y);
                if out == 0.0 && t > 0.05 && l.p.state != MoveState::Vault {
                    (out, up) = (l.p.speed(), l.p.vel.y);
                }
            }
            println!("speed vault at {speed:.1}, Up {hold} s: {out:.1} m/s, {up:.1} up, feet {top:.2} m, {:.1} m in 0.6 s", start - l.p.pos.z);
            assert!(l.did(Trick::SpeedVault) && !l.did(Trick::Vault) && !l.did(Trick::MonkeyHop), "{:?}", l.tricks());
            assert!((out - speed).abs() < 0.35 && up <= 0.01, "{speed} -> {out}");
            assert!(top < TOP + 0.10, "it must stay flat: {top}");
            // And it does not hang on the obstacle on the way.
            assert!(start - l.p.pos.z > speed * 0.6 * 0.80, "stalled at {speed}");
        }
    }
}

#[test]
fn monkey_goes_up_where_speed_goes_on() {
    let run = |mode, hold| {
        let mut l = press(mode, VaultControl::Toggle, 14.0, hold);
        l.until(1.0, |p| p.state != MoveState::Vault);
        l.run(0.05);
        let v = l.p.vel;
        (v.y, l.p.speed(), peak(&mut l, 0.8))
    };
    let ((tup, tout, ttop), (mup, mout, mtop), (sup, sout, stop)) = (run(VaultMode::Monkey, 0.06), run(VaultMode::Monkey, 0.2), run(VaultMode::Speed, 0.2));
    println!("monkey tap: {tup:.1} up, {tout:.1} on, {ttop:.2} m; held: {mup:.1} up, {mout:.1} on, {mtop:.2} m; speed: {sup:.1} up, {sout:.1} on, {stop:.2} m");
    assert!(sup <= 0.01, "only monkey pops");
    assert!((sout - 14.0).abs() < 0.3 && tout < 15.0 && mout < 15.0, "none of them makes speed: {sout} {tout} {mout}");
    assert!(mtop > ttop + 1.0 && ttop > stop + 0.5);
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
                assert!((lerp_angle(last, now, 1.0) - last).abs() < 0.11, "jerked round");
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
        assert!(sliding > speed - 0.1 && sliding < speed + 2.8, "{speed} -> {sliding}");
        assert!(l.p.state == MoveState::Slide && l.p.speed() > speed * 0.9, "the slide died: {}", l.p.speed());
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
    l.vaults = false;
    l.run(0.13); // past the press that belongs to the vault
    l.input.jump = true;
    while !l.did(Trick::EdgeJump) {
        l.tick();
        assert!(l.t < 6.0, "{:?}", l.tricks());
    }
    // Flat: in Speed mode an edge throws nobody up.
    assert!(l.p.vel.y < 3.5, "{}", l.p.vel);
    println!("edge jump at {:.1} m/s, {:.1} up", l.p.speed(), l.p.vel.y);
    assert!(l.did(Trick::EdgeJump) && l.p.speed() >= 17.0 && l.p.pos.y > TOP - 0.2);
}

#[test]
fn by_press_reads_the_mode_from_the_press() {
    let run = |speed: f32, hold: f32| {
        let mut l = press(VaultMode::Monkey, VaultControl::Auto, speed, hold);
        l.run(0.2);
        l
    };
    assert!(run(14.0, 0.3).did(Trick::MonkeyHop), "held is Monkey");
    assert!(run(14.0, 0.05).did(Trick::SpeedVault), "a tap at speed is Speed");
    assert!(run(5.0, 0.05).did(Trick::Vault), "a tap at a jog is a hop");
    // Whatever was chosen, the redirect only comes with Speed.
    let mut l = run(14.0, 0.05);
    l.input.yaw = 1.0;
    l.run(0.35);
    assert!((heading(&l) - 1.0).abs() < 0.05);
}

#[test]
fn the_body_shows_which_vault_it_is() {
    for (mode, control, hold, want) in [
        (VaultMode::Monkey, VaultControl::Toggle, 0.06, VaultMode::Monkey),
        (VaultMode::Monkey, VaultControl::Toggle, 0.25, VaultMode::Monkey),
        (VaultMode::Speed, VaultControl::Toggle, 0.06, VaultMode::Speed),
        (VaultMode::Monkey, VaultControl::Auto, 0.06, VaultMode::Speed),
    ] {
        let mut l = press(mode, control, 13.0, 0.0);
        assert_eq!(l.p.vault_pose(), None, "nothing yet");
        l.input.jump = true;
        let (mut seen, mut last, mut t) = (0.0, None, 0.0);
        for _ in 0..120 {
            l.input.jump = t < hold;
            l.tick();
            t += SIM_DT;
            if let Some((m, age)) = l.p.vault_pose() {
                (seen, last) = (seen + SIM_DT, Some(m));
                assert!(age <= VAULT_POSE + 0.35);
            }
        }
        println!("{mode:?} {control:?} held {hold}: {last:?} for {seen:.2} s");
        assert!(last == Some(want) && (0.35..0.6).contains(&seen), "{seen}");
        assert_eq!(l.p.outfit(1).active.speeding, want == VaultMode::Speed, "and others are told");
    }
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
