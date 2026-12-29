//! What playing by hand turned up, each point held as a rule: wallruns that sink and
//! never climb, kicks that go where one looks, magnets that hold level, boosts worth the
//! gloves, legs that brake, coils that get out of the way, edges that take a hand; and
//! gear that pulls, flies, swings and plants the way it should.

mod common;
use common::*;
use shared::SIM_DT;
use shared::glam::{Vec2, Vec3};
use shared::loadout::*;
use shared::movement::*;
use shared::progress::MAX_LEVEL;
use shared::world::*;
use std::f32::consts::{FRAC_PI_2, PI};

const UP: f32 = 200.0;

/// A long wall on the right, its face at x = 1.6, with nothing under it.
fn wall() -> Solid {
    slab([1.6, -90.0, -400.0], [6.0, 90.0, 90.0])
}

/// On that wall for `held` seconds, having come in at `vel`.
fn on_wall(worn: Loadout, vel: Vec3, held: f32) -> Lab {
    let mut l = midair(&[wall()], Vec3::new(0.8, 0.0, 0.0), vel);
    l.p.loadout = worn;
    assert!(reach_for(&mut l, 1.0, 0.0, 0.6), "never got onto the wall: {:?}", l.tricks());
    l.run(held);
    l
}

fn left(left: LeftGear) -> Loadout {
    Loadout { left, ..Default::default() }
}

fn glove(glove: Glove) -> Loadout {
    Loadout { glove, ..Default::default() }
}

// --- wallruns ----------------------------------------------------------------------

#[test]
fn a_wallrun_only_ever_goes_down_and_only_a_little() {
    for g in Glove::ALL {
        for rise in [-8.0, -2.0, 1.0, 3.0, 6.5] {
            let mut l = midair(&[wall()], Vec3::new(0.8, 0.0, 0.0), Vec3::new(0.0, rise, -12.0));
            l.p.loadout = glove(*g);
            // Looking up as far as it goes changes nothing without a clamp.
            l.input.pitch = 1.2;
            assert!(reach_for(&mut l, 1.0, 0.0, 0.6), "{g:?} at {rise}");
            l.input.pitch = 1.2;
            let (top, start) = (l.p.pos.y, l.t);
            let mut last = top;
            while l.p.state.is_wallrun() {
                assert!(l.p.pos.y <= last + 1e-3, "{g:?} coming in at {rise} climbs: {last} to {}", l.p.pos.y);
                last = l.p.pos.y;
                l.tick();
            }
            let (fall, time) = (top - last, l.t - start);
            assert!(fall > 0.4 && fall / time < 2.6, "{g:?} at {rise}: {fall:.2} m in {time:.2} s");
            if *g == Glove::Runner && rise == 3.0 {
                println!("a wallrun sinks {fall:.2} m in {time:.2} s");
                assert!((1.0..2.2).contains(&fall));
            }
        }
    }
}

#[test]
fn a_jump_held_beside_a_wall_first_uses_its_height() {
    // From a roof, Up held from the take-off: onto the wall near the top of the jump.
    let mut l = wallrun_lab(true);
    let from = l.p.pos.y;
    l.until(1.5, |p| p.state.is_wallrun());
    println!("caught the wall {:.2} m above the roof", l.p.pos.y - from);
    assert!(l.p.pos.y - from > 1.0);
}

#[test]
fn with_a_mag_rail_a_wallrun_is_a_rail() {
    for right in [true, false] {
        for (vy, pitch) in [(4.0, 0.9), (0.0, 0.0), (-9.0, -0.9)] {
            let s = if right { 1.0 } else { -1.0 };
            let side = if right { wall() } else { slab([-6.0, -90.0, -400.0], [-1.6, 90.0, 90.0]) };
            let mut l = midair(&[side], Vec3::new(0.8 * s, 0.0, 0.0), Vec3::new(0.0, vy, -12.0));
            l.p.loadout = left(LeftGear::MagRail);
            assert!(reach_for(&mut l, s, 0.0, 0.6));
            l.input.pitch = pitch;
            let y = l.p.pos.y;
            while l.p.state.is_wallrun() {
                assert!((l.p.pos.y - y).abs() < 0.01, "off the level by {}", l.p.pos.y - y);
                l.tick();
            }
        }
    }
}

#[test]
fn only_a_clamp_climbs_on_a_wallrun() {
    let rise = |worn: Loadout, pitch: f32| {
        let mut l = on_wall(worn, Vec3::new(0.0, 2.0, -12.0), 0.0);
        let y = l.p.pos.y;
        l.input.pitch = pitch;
        l.run(0.9);
        l.p.pos.y - y
    };
    let (up, level, down) = (rise(left(LeftGear::Clamp), 0.9), rise(left(LeftGear::Clamp), 0.0), rise(left(LeftGear::Clamp), -0.9));
    println!("clamp looking up {up:+.2} m, level {level:+.2}, down {down:+.2}; bare looking up {:+.2}", rise(Loadout::default(), 0.9));
    assert!(up > 3.0 && level.abs() < 0.15 && down < -4.0);
    assert!(rise(Loadout::default(), 0.9) < 0.0);
}

#[test]
fn a_kick_goes_where_one_looks_with_a_step_of_clearance() {
    // Early (a dash) and late (a kick), W held, looking along the wall and ever further
    // out from it, and into it.
    for held in [0.05, 0.7] {
        for yaw in [-0.5f32, 0.0, 0.2, 0.5, 1.0, FRAC_PI_2] {
            let mut l = on_wall(Loadout::default(), Vec3::new(0.0, 2.0, -14.5), held);
            l.kick(yaw);
            assert!(l.did(if held < 0.3 { Trick::WallrunDash } else { Trick::WallKick }));
            let v = l.p.vel.with_y(0.0);
            let look = look_flat(yaw);
            let off = v.normalize().angle_between(look).to_degrees();
            println!("held {held:.2} s, looking {:.0} degrees out: {:.1} m/s, {:.1} off the wall, {off:.0} degrees off the view", yaw.to_degrees(), v.length(), -v.x);
            assert!(v.x < -1.5, "it has to clear the wall");
            if yaw >= 0.2 {
                assert!(off < 2.0, "{off} degrees off the view");
            } else {
                // Along the wall or into it: on along it, with no more than a step out.
                assert!(-v.x < 2.1 && -v.z > v.length() * 0.95, "{v}");
            }
        }
    }
}

#[test]
fn holding_up_can_be_what_keeps_a_wallrun_going() {
    // The setting on: held, it lasts its whole time, through any number of ticks.
    let mut l = midair(&[wall()], Vec3::new(0.8, 0.0, 0.0), Vec3::new(0.0, 2.0, -14.5));
    l.p.hold_to_wallrun = true;
    l.input = MoveInput { wish: Vec2::Y, yaw: -0.2, jump: true, ..Default::default() };
    l.until(0.6, |p| p.state.is_wallrun());
    l.input.yaw = 0.0;
    let time = l.until(3.0, |p| !p.state.is_wallrun());
    assert!((time - 1.35).abs() < 0.03 && !l.did(Trick::WallrunDash) && !l.did(Trick::WallKick), "{time} {:?}", l.tricks());
    // Let go of after a moment: a crisp dash at once, without another press.
    for (held, want) in [(0.05, Trick::WallrunDash), (0.12, Trick::WallrunDash), (0.8, Trick::WallKick)] {
        let mut l = midair(&[wall()], Vec3::new(0.8, 0.0, 0.0), Vec3::new(0.0, 2.0, -14.5));
        l.p.hold_to_wallrun = true;
        l.input = MoveInput { wish: Vec2::Y, yaw: -0.2, jump: true, ..Default::default() };
        l.until(0.6, |p| p.state.is_wallrun());
        l.input.yaw = 0.0;
        l.run(held);
        assert!(l.p.state.is_wallrun());
        l.input.jump = false;
        l.tick();
        assert!(l.did(want) && !l.p.state.is_wallrun(), "held {held}: {:?}", l.tricks());
        l.run(0.3);
        assert_eq!(l.tricks().iter().filter(|t| **t == want).count(), 1);
    }
    // Off, letting go does nothing: that is what it always was.
    let mut l = on_wall(Loadout::default(), Vec3::new(0.0, 2.0, -14.5), 0.3);
    assert!(l.p.state.is_wallrun() && !l.input.jump);
    l.tap_jump();
    assert!(l.did(Trick::WallrunDash));
}

// --- mag jump, climb boosts ----------------------------------------------------------

#[test]
fn a_mag_jump_pops_off_the_wall_and_turns_right_back_onto_it() {
    // Along the wall by a static long jump, bounce, and turn back for a wallrun.
    let mut l = midair(&[wall()], Vec3::new(1.0, 0.0, 0.0), Vec3::Y * 2.0);
    l.p.loadout = left(LeftGear::MagRail);
    l.input = MoveInput { wish: Vec2::Y, yaw: 0.45, charge: true, ..Default::default() };
    // Back to the wall just enough for it to count as behind.
    l.input.yaw = 1.0;
    l.tap_jump();
    l.input.charge = false;
    assert!(l.did(Trick::Slj), "{:?}", l.tricks());
    l.input.yaw = 0.0;
    l.run(0.05);
    l.input.left = true;
    l.tick();
    l.input.left = false;
    assert!(l.did(Trick::MagJump), "{:?}", l.tricks());
    let out = -l.p.vel.x;
    println!("mag jump leaves the wall at {out:.1} m/s");
    assert!(out < 7.0, "straight across the street");
    // Leaning back toward the wall, and Up once the bounce is over: pressed at once it
    // would be the dash.
    l.input.yaw = -0.7;
    let (mut far, start) = (0f32, l.t);
    while !l.p.state.is_wallrun() {
        l.input.jump = l.t - start > 0.35;
        l.tick();
        far = far.max(1.6 - l.p.pos.x);
        if 1.6 - l.p.pos.x < 1.0 && l.t - start > 0.3 {
            l.input.yaw = -0.2;
        }
        assert!(l.t - start < 1.5, "never came back: {} {}", l.p.pos, l.p.vel);
    }
    println!("{far:.1} m off the wall at most, back on it after {:.2} s", l.t - start);
    assert!(far < 3.6);
}

#[test]
fn a_crisp_boost_on_the_best_gloves_is_worth_fifteen_metres() {
    let tune = Tuning::default();
    let at = |g: Glove, level: u32| boost_height(&tune, 0.050, 1.0, glove(g).perks(level).climb);
    let all: Vec<f32> = Glove::ALL[..14].iter().map(|g| at(*g, 1)).collect();
    println!("one boost at 50 ms, bare hands up: {all:.1?}, adaptive at its best {:.1}", at(Glove::Adaptive, MAX_LEVEL));
    for g in [Glove::Radiant, Glove::Gilded, Glove::Celestial] {
        assert!((14.0..=16.0).contains(&at(g, 1)), "{g:?} {}", at(g, 1));
    }
    assert!((14.0..=16.0).contains(&at(Glove::Adaptive, MAX_LEVEL)) && at(Glove::Adaptive, 1) < 4.5);
    // Up in steps, no step a cliff.
    for w in all.windows(2) {
        assert!(w[1] >= w[0] && w[1] < w[0] * 1.35 + 0.01, "{} to {}", w[0], w[1]);
    }
    // And flown, not just worked out: hands on, flick round and up, tap.
    let facade = slab([-20.0, 0.0, -14.0], [20.0, 90.0, -10.0]);
    let mut l = Lab::new(&[runway(200.0), facade], Vec3::new(0.0, 0.05, -9.5));
    l.p.loadout = glove(Glove::Celestial);
    l.input.jump = true;
    l.until(1.0, |p| p.state == MoveState::WallClimb);
    let from = l.p.pos.y;
    l.input.jump = false;
    (l.input.yaw, l.input.pitch) = (PI, 1.0);
    l.run(0.042);
    l.input.jump = true;
    l.tick();
    assert!(l.did(Trick::Wcb), "{:?}", l.tricks());
    let ms = l.p.last_boost.unwrap().ms;
    let mut top = from;
    for _ in 0..240 {
        l.tick();
        top = top.max(l.p.pos.y);
    }
    println!("flown at {ms:.0} ms: {:.1} m", top - from);
    assert!((40.0..60.0).contains(&ms) && (14.0..17.0).contains(&(top - from)));
}

// --- legs ----------------------------------------------------------------------------

/// Landing at `speed` on a long floor, W held.
fn landing(speed: f32) -> Lab {
    let mut l = Lab::new(&[runway(900.0)], Vec3::new(0.0, 0.05, 0.0));
    l.p.pos.y = 0.4;
    l.p.vel = Vec3::new(0.0, -1.0, -speed);
    l.p.grounded = false;
    l.p.state = MoveState::Air;
    l.input.wish = Vec2::Y;
    l.until(1.0, |p| p.grounded);
    l
}

#[test]
fn legs_lose_dash_speed_fast_and_a_slide_keeps_it() {
    for speed in [13.0, 16.0, 20.0, 26.0, 34.0] {
        let mut l = landing(speed);
        let t = l.until(2.0, |p| p.speed() < 10.7 * 1.03);
        let mut s = landing(speed);
        s.input.down = true;
        s.run(t);
        println!("{speed:.0} m/s: down to a run in {t:.2} s; in a slide still {:.1}", s.p.speed());
        assert!((0.2..=0.60).contains(&t), "{t}");
        assert!(speed > 21.0 || t <= 0.46);
        assert!(s.p.state == MoveState::Slide && s.p.speed() > speed * 0.93);
        l.run(1.0);
        assert!((l.p.speed() - 10.7).abs() < 0.1, "a run is a run: {}", l.p.speed());
    }
}

#[test]
fn hopping_does_not_carry_dash_speed_either() {
    let mut l = landing(20.0);
    let mut at = vec![];
    for _ in 0..5 {
        l.tap_jump();
        l.run(0.05);
        at.push(l.p.speed());
        l.until(2.0, |p| p.grounded);
    }
    println!("hop by hop from 20 m/s: {at:.1?}");
    assert!(at[1] < 13.5 && at[3] < 11.5, "{at:?}");
    // At a run, hops cost nothing.
    let mut l = landing(10.7);
    for _ in 0..4 {
        l.tap_jump();
        l.until(2.0, |p| p.grounded);
    }
    assert!(l.p.speed() > 10.5);
    // A slide jump and a long jump are made of speed and keep it.
    let mut l = landing(20.0);
    l.input.down = true;
    l.run(0.1);
    l.input.down = false;
    l.tap_jump();
    assert!(l.did(Trick::SlideJump) && l.p.speed() > 20.0);
}

#[test]
fn a_roll_and_a_speed_vault_still_lead_into_a_slide_with_everything() {
    let mut l = Lab::new(&[runway(900.0)], Vec3::new(0.0, 0.05, 0.0));
    l.p = PlayerSim::new(Vec3::Y * 8.0, 0.0);
    l.p.vel = Vec3::new(0.0, 0.0, -20.0);
    l.input = MoveInput { wish: Vec2::Y, ..Default::default() };
    l.until(2.0, |p| p.pos.y < 1.5);
    l.input.down = true;
    l.until(1.0, |p| p.state == MoveState::Roll);
    l.until(1.0, |p| p.state == MoveState::Slide);
    assert!(l.p.speed() > 20.0, "roll into slide: {}", l.p.speed());
}

// --- coils ---------------------------------------------------------------------------

#[test]
fn a_coil_never_keeps_anyone_off_a_wall() {
    // Down tapped or held at every moment from before the wall to after it, Up pressed as
    // always: the wallrun starts, holds and dashes just as without any of that.
    let run = |from: f32, hold: f32| {
        let mut l = midair(&[wall()], Vec3::new(0.2, 0.0, 0.0), Vec3::new(1.6, 4.0, -14.5));
        l.input = MoveInput { wish: Vec2::Y, yaw: -0.15, ..Default::default() };
        let mut on = None;
        for k in 0..140 {
            let t = k as f32 * SIM_DT;
            l.input.down = (from..from + hold).contains(&t);
            l.input.jump = t > 0.25 && on.is_none();
            l.tick();
            if l.p.state.is_wallrun() && on.is_none() {
                on = Some(t);
                l.input.yaw = 0.0;
            }
            if on.is_some_and(|o| t - o > 0.10) {
                break;
            }
        }
        let caught = on.unwrap_or_else(|| panic!("Down from {from} for {hold}: no wallrun, {:?} {}", l.tricks(), l.p.pos));
        assert!(l.p.state.is_wallrun(), "Down from {from} for {hold} s let go of the wall: {:?}", l.tricks());
        l.tap_jump();
        assert!(l.tricks().iter().any(|t| matches!(t, Trick::WallrunDash | Trick::CoilDash)), "{:?}", l.tricks());
        (caught, l.p.speed())
    };
    let (plain, speed) = run(9.0, 0.0);
    let mut worst = 0f32;
    for k in 0..24 {
        for hold in [0.03, 0.15, 0.8] {
            let (caught, dash) = run(k as f32 * 0.02, hold);
            worst = worst.max(caught - plain);
            assert!(caught < plain + 0.05 && dash > speed - 0.5, "from {k}, {hold} s: caught at {caught} not {plain}, {dash} not {speed}");
        }
    }
    println!("with a coil the wall is caught at most {:.0} ms later", worst * 1000.0);
}

#[test]
fn coil_wall_jump_wallrun_dash_every_single_time() {
    let mut n = 0;
    for down_for in [0.02, 0.06, 0.12, 0.25, 0.5, 0.9] {
        for wait in [0.02, 0.05, 0.09, 0.14] {
            for height in [1.0, 4.0, 7.0] {
                let walls = [wall(), slab([-20.0, -90.0, 1.0], [1.6, 90.0, 5.0])];
                let mut l = midair(&walls, Vec3::new(0.85, 0.0, 0.2), Vec3::Y * height);
                let start = l.t;
                let hold = |l: &mut Lab| l.input.down = l.t - start < down_for;
                hold(&mut l);
                l.input.wish = Vec2::Y;
                while l.t - start < wait {
                    hold(&mut l);
                    l.tick();
                }
                l.input.charge = true;
                hold(&mut l);
                l.tap_jump();
                l.input.charge = false;
                assert!(l.did(Trick::Slj), "{down_for} {wait} {height}: {:?}", l.tricks());
                for _ in 0..8 {
                    hold(&mut l);
                    l.tick();
                }
                l.input.yaw = -0.15;
                l.input.jump = true;
                let t0 = l.t;
                while !l.p.state.is_wallrun() {
                    hold(&mut l);
                    l.tick();
                    assert!(l.t - t0 < 0.35, "no wall after coiling {down_for} s: {:?} {}", l.tricks(), l.p.vel);
                }
                l.input.yaw = 0.0;
                l.input.jump = false;
                for _ in 0..6 {
                    hold(&mut l);
                    l.tick();
                }
                l.tap_jump();
                assert!(l.did(Trick::CoilDash), "{down_for} {wait} {height}: {:?}", l.tricks());
                n += 1;
            }
        }
    }
    println!("{n} of {n}");
}

// --- edges of roofs ----------------------------------------------------------------------

/// A roof 40 m up, its edge at x = 0 facing +X, with a street far below.
fn tower(kerb: bool) -> Vec<Solid> {
    let mut s = vec![slab([-40.0, 0.0, -300.0], [0.0, 40.0, 300.0]), slab([-300.0, -2.0, -300.0], [300.0, 0.0, 300.0])];
    if kerb {
        s.push(slab([-0.4, 39.8, -300.0], [0.06, 40.3, 300.0]));
    }
    s
}

#[test]
fn the_edge_of_a_roof_takes_a_hand_from_beside_it_and_from_below() {
    // Alongside a building, feet anywhere from well below the edge to just past it, one
    // press of Up: over it and onto the roof.
    for kerb in [false, true] {
        for mode in [VaultMode::Monkey, VaultMode::Speed] {
            for (vel, yaw, what) in [
                (Vec3::new(-2.0, 1.5, -13.0), 0.0, "along it"),
                (Vec3::new(-7.0, 1.0, -9.0), 0.6, "at a slant"),
                (Vec3::new(-11.0, 0.5, 0.0), FRAC_PI_2, "straight at it"),
                (Vec3::new(-1.0, 6.0, -9.0), 0.3, "rising past it"),
            ] {
                let mut worked = vec![];
                for k in 0..26 {
                    let feet = -2.0 + k as f32 * 0.1;
                    let edge = if kerb { 40.3 } else { 40.0 };
                    let mut l = Lab::new(&tower(kerb), Vec3::new(8.0, 0.05, 0.0));
                    l.p = PlayerSim::new(Vec3::new(0.85, edge + feet, 0.0), yaw);
                    l.p.vel = vel;
                    l.p.vault_mode = mode;
                    // Both arms have been used on the way here.
                    (l.p.left_wallrun_used, l.p.right_wallrun_used) = (true, true);
                    l.input = MoveInput { wish: Vec2::Y, yaw, ..Default::default() };
                    l.run(0.13);
                    l.p.pos.y = edge + feet;
                    l.p.vel = vel;
                    l.tap_jump();
                    l.run(0.05);
                    // Over it by hand, or high enough to simply step down onto it.
                    let over = l.p.state == MoveState::Vault || l.did(Trick::LedgeVault) || l.did(Trick::Vault);
                    if over || feet > -0.45 {
                        l.until(4.0, |p| p.grounded || p.state == MoveState::Dead);
                        let there = l.p.pos.y > 39.9 && l.p.pos.x < 0.0;
                        assert!(there || !over, "{what}, {feet:.1} m: ended at {}", l.p.pos);
                        if there {
                            worked.push(feet);
                        }
                    }
                }
                let (low, high) = (worked.first().copied().unwrap_or(9.0), worked.last().copied().unwrap_or(-9.0));
                println!("{mode:?}, kerb {kerb}, {what}: from {low:+.1} to {high:+.1} m");
                let need = if mode == VaultMode::Speed { -1.7 } else { -1.2 };
                // Along the wall, one that high above can still be run along instead.
                let need = if what == "along it" { -1.1 } else { need };
                assert!(low <= need && high >= 0.3, "{mode:?} {what}, kerb {kerb}: only {worked:.1?}");
                assert!(worked.len() as f32 >= (high - low) / 0.1 - 0.5, "holes in between: {worked:.1?}");
            }
        }
    }
}

#[test]
fn a_ledge_speed_vault_dash_keeps_its_speed_into_a_slide() {
    // Up out of a wallrun, past the lip, over it and into a slide.
    let mut l = Lab::new(&tower(true), Vec3::new(8.0, 0.05, 0.0));
    l.p = PlayerSim::new(Vec3::new(0.85, 38.4, 60.0), 0.0);
    l.p.vel = Vec3::new(-1.0, 2.0, -12.0);
    l.p.vault_mode = VaultMode::Speed;
    assert!(reach_for(&mut l, -1.0, 0.0, 0.5), "{:?}", l.tricks());
    l.run(0.5);
    // Kick up along the wall, then Up again as the edge comes by.
    l.tap_jump();
    assert!(l.did(Trick::WallKick));
    l.input.yaw = 0.35;
    l.until(1.0, |p| p.vel.y < 3.5);
    let before = l.p.speed();
    l.tap_jump();
    l.input.down = true;
    l.until(0.5, |p| p.state == MoveState::Vault);
    l.until(2.0, |p| p.state == MoveState::Slide);
    println!("wallrun, kick, ledge speed vault, slide: {before:.1} -> {:.1} m/s", l.p.speed());
    assert!(l.did(Trick::LedgeVault) && l.did(Trick::Slide), "{:?}", l.tricks());
    assert!(l.p.speed() > before - 0.3 && l.p.speed() < before + 3.0 && l.p.pos.y > 39.9, "{before} {}", l.p.speed());
}

#[test]
fn in_speed_mode_the_edge_underfoot_is_a_leap() {
    let gap = [slab([-20.0, -30.0, 0.0], [20.0, 0.0, 40.0]), slab([-20.0, -30.0, -200.0], [20.0, -1.0, -7.0])];
    let leap = |mode: VaultMode, from: f32| {
        let mut l = Lab::new(&gap, Vec3::new(0.0, 0.05, 25.0));
        l.p.vault_mode = mode;
        l.forward().until(5.0, |p| p.pos.z < from);
        l.tap_jump();
        let v = (l.p.speed(), l.p.vel.y);
        l.input.down = mode == VaultMode::Speed;
        l.until(3.0, |p| p.grounded);
        (l, v)
    };
    // From a stride before it up to the very edge.
    for from in [0.9, 0.6, 0.3] {
        let (l, (speed, up)) = leap(VaultMode::Speed, from);
        println!("edge jump in speed mode {from} m before the edge: {speed:.1} m/s, {up:.1} up, lands at {:.1} m", -l.p.pos.z);
        assert!(l.did(Trick::EdgeJump) && l.did(Trick::Slide), "{:?}", l.tricks());
        assert!(speed > 13.0 && up < 6.0 && l.p.pos.z < -7.0 && l.p.pos.y > -1.1, "it has to clear what a jump clears");
    }
    // In Monkey mode the same speed goes higher, and there is no slide waiting.
    let (l, (speed, up)) = leap(VaultMode::Monkey, 0.6);
    assert!(speed > 13.0 && up > 7.0 && !l.did(Trick::Slide));
    let mut l = Lab::new(&gap, Vec3::new(0.0, 0.05, 25.0));
    l.p.vault_mode = VaultMode::Speed;
    l.forward().until(5.0, |p| p.pos.z < 6.0);
    l.tap_jump();
    assert!(!l.did(Trick::EdgeJump) && l.p.vel.y > 7.0);
    // And a charge asks for the long jump.
    let mut l = Lab::new(&gap, Vec3::new(0.0, 0.05, 25.0));
    l.p.vault_mode = VaultMode::Speed;
    l.forward().until(5.0, |p| p.pos.z < 0.8);
    l.input.charge = true;
    l.tap_jump();
    assert!(l.did(Trick::LongJump) && !l.did(Trick::EdgeJump));
}

#[test]
fn dropdown_wall_jump_wallrun_ledge_speed_vault_slide() {
    for double in [false, true] {
        for kerb in [false, true] {
            let mut l = Lab::new(&tower(kerb), Vec3::new(-0.8, 40.4, 0.0));
            l.run(0.3);
            l.p.vault_mode = VaultMode::Speed;
            l.input.down = true;
            l.tick();
            l.input.down = false;
            l.until(1.0, |p| p.state == MoveState::Dropdown && p.pos.y < 39.2);
            // Off the wall, along it, and Up again for the wall.
            l.input.wish = Vec2::Y;
            l.input.charge = true;
            l.tap_jump();
            l.input.charge = false;
            // Pressed on the way over the edge, it waits for the feet to be past it.
            let before = l.t;
            while !l.did(Trick::Slj) {
                l.tick();
                assert!(l.t - before < 0.12, "the press was lost: {:?}", l.tricks());
            }
            l.run(0.05);
            l.input.yaw = 0.12;
            l.input.jump = false;
            l.tick();
            l.input.jump = true;
            let t = l.until(0.45, |p| p.state == MoveState::WallrunL);
            l.input.jump = false;
            l.input.yaw = 0.0;
            l.run(0.10);
            if double {
                l.input.yaw = PI;
                l.input.quickturn = true;
                l.tick();
                l.input.quickturn = false;
                assert_eq!(l.p.state, MoveState::WallrunR);
                l.run(0.10);
            }
            // Dash along it, a look at the roof, and Up at its edge.
            l.tap_jump();
            assert!(l.did(if double { Trick::DoubleWallrunDash } else { Trick::ChargedDash }), "{:?}", l.tricks());
            let dash = l.p.speed();
            l.input.yaw = if double { PI - 0.3 } else { 0.3 };
            l.run(0.12);
            l.tap_jump();
            l.input.down = true;
            l.until(0.4, |p| p.state == MoveState::Vault);
            l.until(2.0, |p| p.state == MoveState::Slide);
            println!("double {double}, kerb {kerb}: on the wall after {t:.2} s, dash {dash:.1}, slide on the roof {:.1} m/s   {:?}", l.p.speed(), l.tricks());
            assert!(l.did(Trick::DropdownDash) && l.p.pos.y > 39.9 && l.p.pos.x < 0.1, "{:?} at {}", l.tricks(), l.p.pos);
            assert!(l.p.speed() > dash && l.p.health == 100.0);
        }
    }
}

// --- winch --------------------------------------------------------------------------------

fn hooked(vel: Vec3, dist: f32) -> Lab {
    let far = slab([-60.0, -90.0, -dist - 6.0], [60.0, 90.0, -dist]);
    let mut l = midair(&[far], Vec3::ZERO, vel);
    l.p.loadout = left(LeftGear::Grappler);
    l.input.wish = Vec2::Y;
    l.input.left = true;
    l
}

#[test]
fn the_winch_hauls_and_does_not_warp() {
    let mut l = hooked(Vec3::NEG_Z * 10.0, 13.0);
    let (from, start) = (l.p.pos, l.t);
    l.tick();
    let mut last = l.p.vel.length();
    let mut fastest = 0f32;
    let mut worst = 0f32;
    while l.p.state == MoveState::Swing {
        l.tick();
        let v = l.p.vel.length();
        worst = worst.max(v - last);
        fastest = fastest.max(v);
        last = v;
        assert!((l.p.pos.x - from.x).abs() < 0.05, "it swings");
    }
    println!("hauled {:.1} m in {:.2} s, {fastest:.1} m/s at most", l.p.pos.distance(from), l.t - start);
    assert!((13.0..14.6).contains(&fastest) && worst < 0.5);
    assert!((0.6..1.3).contains(&(l.t - start)));
}

#[test]
fn up_during_a_pull_makes_no_speed_except_as_the_timed_dash() {
    for entry in [6.0, 10.7, 18.0] {
        let run = |press: f32| {
            let mut l = hooked(Vec3::NEG_Z * entry, 12.0);
            l.tick();
            l.run(press);
            if l.p.state != MoveState::Swing {
                return None;
            }
            l.input.jump = true;
            l.tick();
            l.input.jump = false;
            l.input.left = false;
            let mut top = 0f32;
            for _ in 0..30 {
                top = top.max(l.p.speed());
                l.tick();
            }
            Some((l.did(Trick::GrappleDash), top))
        };
        // Right at the start it is a dash.
        let timed = run(0.05).unwrap();
        println!("in at {entry:.1}, Up right away: {timed:?}");
        assert!(timed.0 && timed.1 > entry.max(8.5) + 5.0);
        for press in [0.35, 0.45, 0.55, 0.65] {
            let Some((dash, top)) = run(press) else { continue };
            println!("in at {entry:.1}, Up after {press:.2} s: {top:.1} m/s");
            assert!(!dash && top <= entry.max(14.0) + 0.6, "in at {entry}, Up after {press}: {top}");
        }
    }
}

// --- wings -----------------------------------------------------------------------------------

#[test]
fn charge_fires_the_wingsuit_forward_and_has_to_come_back() {
    let floor = slab([-300.0, -202.0, -3000.0], [300.0, -200.0, 300.0]);
    let fly = |charge: bool| {
        let mut l = midair(&[floor], Vec3::Y * 200.0, Vec3::new(0.0, -2.0, -24.0));
        l.p.loadout.back = BackGear::Wingsuit;
        l.input.back = true;
        l.tick();
        l.input.back = false;
        assert_eq!(l.p.state, MoveState::Wingsuit);
        l.run(0.3);
        l.input.charge = charge;
        l.tick();
        l.input.charge = false;
        l.run(0.2);
        l
    };
    let (plain, fired) = (fly(false), fly(true));
    println!("0.2 s after a charge: {:.1} m/s against {:.1}", fired.p.vel.length(), plain.p.vel.length());
    assert!(fired.did(Trick::WingBoost) && fired.p.vel.length() > plain.p.vel.length() + 4.0);
    assert!(fired.p.vel.normalize().dot(look_dir(0.0, 0.0)) > 0.95, "forward");
    // A second one has to wait for the bar.
    let mut l = fired;
    for _ in 0..6 {
        l.input.charge = !l.input.charge;
        l.run(0.05);
    }
    assert_eq!(l.tricks().iter().filter(|t| **t == Trick::WingBoost).count(), 1);
    l.input.charge = false;
    l.run(1.7);
    l.input.charge = true;
    l.tick();
    assert_eq!(l.tricks().iter().filter(|t| **t == Trick::WingBoost).count(), 2);
}

#[test]
fn the_flight_gauge_tells_the_truth() {
    let floor = slab([-300.0, -202.0, -9000.0], [300.0, -200.0, 300.0]);
    for back in [BackGear::Glider, BackGear::Wingsuit] {
        let mut l = midair(&[floor], Vec3::Y * 1500.0, Vec3::new(0.0, -2.0, -24.0));
        l.p.loadout.back = back;
        let (full, secs) = l.p.flight_left(&l.tune).unwrap();
        assert!(full == 1.0 && secs == if back == BackGear::Glider { 10.0 } else { 12.0 });
        l.input.back = true;
        l.tick();
        l.input.back = false;
        // It only ever goes down, and what it says is left is what is left.
        let mut last = 1.0;
        l.run(3.0);
        let (_, said) = l.p.flight_left(&l.tune).unwrap();
        let start = l.t;
        while l.p.flying() {
            l.tick();
            let (left, _) = l.p.flight_left(&l.tune).unwrap();
            assert!(left <= last);
            last = left;
            assert!(l.t < 60.0);
        }
        println!("{back:?}: said {said:.1} s, lasted {:.1} s", l.t - start);
        assert!(((l.t - start) - said).abs() < 1.6 && last < 0.01);
    }
    // Faster is thirstier, and the gauge knows.
    let left_at = |speed: f32| {
        let mut l = midair(&[floor], Vec3::Y * 1500.0, Vec3::new(0.0, -2.0, -speed));
        l.p.loadout.back = BackGear::Wingsuit;
        l.input.back = true;
        l.tick();
        l.p.flight_left(&l.tune).unwrap().1
    };
    assert!(left_at(40.0) < left_at(24.0) * 0.6);
    assert!(midair(&[floor], Vec3::ZERO, Vec3::ZERO).p.flight_left(&Tuning::default()).is_none());
    // A vault on the way fills it to the brim.
    let mut l = midair(&[slab([-30.0, -3.0, -40.4], [30.0, 0.9, -40.0]), slab([-30.0, -3.0, -90.0], [30.0, -0.2, 10.0])], Vec3::Y * 0.1, Vec3::new(0.0, 0.0, -26.0));
    l.p.loadout.back = BackGear::Wingsuit;
    l.input.back = true;
    l.tick();
    l.input.back = false;
    l.p.vel = Vec3::new(0.0, 1.0, -26.0);
    l.input.wish = Vec2::Y;
    l.vaults = true;
    l.until(3.0, |p| p.state == MoveState::Vault || p.grounded);
    if l.did(Trick::WingVault) {
        l.run(0.5);
        assert_eq!(l.p.flight_left(&l.tune).unwrap().0, 1.0);
    }
}

// --- thrusters ---------------------------------------------------------------------------------

#[test]
fn thrusters_answer_to_the_chord_or_to_a_key_of_their_own() {
    let run = |own_key: bool, press: fn(&mut MoveInput)| {
        let mut l = midair(&[], Vec3::ZERO, Vec3::new(0.0, -4.0, -10.0));
        l.p.loadout.leg = LegGear::Thrusters;
        l.p.thrusters_key = own_key;
        l.input.wish = Vec2::Y;
        l.run(0.1);
        press(&mut l.input);
        l.tick();
        l.did(Trick::JetJump) && l.p.vel.y > 8.0
    };
    let chord: fn(&mut MoveInput) = |i| (i.crouch, i.jump) = (true, true);
    let key: fn(&mut MoveInput) = |i| i.leg = true;
    assert!(run(false, chord) && !run(false, key), "original");
    assert!(run(true, key) && !run(true, chord), "a key of its own");
}

// --- ropes ----------------------------------------------------------------------------------------

#[test]
fn a_long_rope_over_a_street_never_drags_its_runner_along_it() {
    // A spot 24 m up in a canyon of a street, caught from all round.
    let street = slab([-90.0, -2.0, -300.0], [90.0, 0.0, 300.0]);
    let spot = Vec3::new(0.0, 24.0, 0.0);
    for (from, vel) in [(Vec3::new(0.0, 14.0, 20.0), Vec3::new(0.0, -6.0, -12.0)), (Vec3::new(9.0, 20.0, 22.0), Vec3::new(-3.0, 0.0, -14.0)), (Vec3::new(0.0, 6.0, 14.0), Vec3::new(0.0, 2.0, -11.0))] {
        let mut l = Lab::with(&[street], Features::default().with_anchors(vec![spot]), Vec3::new(60.0, 0.05, 0.0));
        l.p = PlayerSim::new(from, 0.0);
        l.p.vel = vel;
        l.p.loadout.glove = Glove::AnchorHook;
        l.input = MoveInput { wish: Vec2::Y, pitch: 0.4, right: true, ..Default::default() };
        l.tick();
        l.input.right = false;
        assert_eq!(l.p.state, MoveState::Tether, "{from}");
        let (mut low, mut fast) = (f32::MAX, 0f32);
        l.until(6.0, |p| {
            low = low.min(p.pos.y);
            fast = fast.max(p.vel.length());
            p.pos.z < -8.0
        });
        println!("caught from {from}: {low:.1} m over the street at the lowest, {fast:.1} m/s");
        assert!(l.p.state == MoveState::Tether && low > 0.8 && fast > 13.0);
    }
}

#[test]
fn the_anchor_hook_leaves_the_left_arm_alone() {
    let spot = Vec3::new(0.0, UP + 9.0, -9.0);
    let mut l = midair(&[wall()], Vec3::new(0.7, 0.0, 0.0), Vec3::NEG_Z * 9.0);
    l.features = Features::default().with_anchors(vec![spot]);
    l.p.loadout = Loadout { glove: Glove::AnchorHook, left: LeftGear::Pulse, ..Default::default() };
    l.input.pitch = 0.7;
    l.input.left = true;
    l.tick();
    l.input.left = false;
    assert!(l.did(Trick::Pulse) && !l.did(Trick::Tether), "the left key is the left arm's");
    l.tick();
    l.input.right = true;
    l.tick();
    assert!(l.did(Trick::Tether) && l.p.state == MoveState::Tether);
    // Held it stays, and the next press lets go.
    l.run(0.3);
    assert_eq!(l.p.state, MoveState::Tether);
    l.input.right = false;
    l.tick();
    l.input.right = true;
    l.tick();
    assert!(l.p.rope.is_none());
    // Without the hook that key does nothing at all.
    let mut l = midair(&[], Vec3::ZERO, Vec3::NEG_Z * 9.0);
    l.features = Features::default().with_anchors(vec![spot]);
    l.p.loadout = left(LeftGear::Tether);
    l.input.pitch = 0.7;
    l.input.right = true;
    l.run(0.1);
    assert!(l.p.rope.is_none() && l.log.is_empty(), "{:?}", l.log);
}

// --- cables ---------------------------------------------------------------------------------------

/// A cable 40 m long going up at `slope`, caught at its low end at `speed` uphill.
fn uphill(slope: f32, speed: f32, worn: LeftGear, placed: bool) -> (Lab, Zipline) {
    let low = Vec3::new(0.0, 20.0, 0.0);
    let line = Zipline { a: low, b: low + Vec3::new(0.0, slope, -1.0).normalize() * 40.0 };
    let city = if placed { vec![] } else { vec![Zipline { a: line.b, b: line.a }] };
    let mut l = Lab::with(&[slab([-90.0, -2.0, -200.0], [90.0, 0.0, 90.0])], Features::new(vec![], vec![], city), Vec3::new(30.0, 0.05, 0.0));
    if placed {
        l.p.other_lines = vec![line];
    }
    let hands = line.a + line.dir() * 5.0;
    let (worn_, other) = (left(worn), l.p.other_lines.clone());
    l.p = PlayerSim::new(hands - Vec3::Y * 2.3, 0.0);
    (l.p.loadout, l.p.other_lines) = (worn_, other);
    l.p.vel = line.dir() * speed;
    l.input = MoveInput { wish: Vec2::Y, pitch: 0.2, ..Default::default() };
    l.until(0.5, |p| p.state == MoveState::Zipline);
    (l, line)
}

#[test]
fn uphill_takes_a_run_or_a_rail() {
    for placed in [true, false] {
        let climb = |speed: f32, worn: LeftGear| {
            let (mut l, line) = uphill(0.35, speed, worn, placed);
            let (mut top, mut slid) = (0f32, false);
            let mut pace = vec![];
            for _ in 0..(8.0 / SIM_DT) as usize {
                if l.p.state != MoveState::Zipline {
                    break;
                }
                let ride = l.p.zip.unwrap();
                let along = (l.p.pos + Vec3::Y * ZIP_HANG - line.a).dot(line.dir());
                top = top.max(along);
                slid |= l.p.vel.dot(line.dir()) < -1.0;
                pace.push(ride.speed);
                l.tick();
            }
            (top, slid, pace)
        };
        let (slow, back, _) = climb(6.0, LeftGear::None);
        let (fast, back2, _) = climb(14.0, LeftGear::None);
        println!("placed {placed}: from 5 m at 6 m/s up to {slow:.1} m, at 14 m/s to {fast:.1} m of 40");
        assert!(back && back2, "without the speed for it, it slides back down");
        assert!(slow < 12.0 && fast > slow + 8.0 && fast < 36.0);
        // With a rail the way in makes no difference: up at a steady pace, right to the top.
        for speed in [0.5, 6.0, 22.0] {
            let (top, back, pace) = climb(speed, LeftGear::MagRail);
            let steady = pace[pace.len() / 3];
            assert!(top > 37.0 && !back, "rail at {speed}: {top}");
            assert!((17.0..21.5).contains(&steady), "{steady}");
        }
        // Hardly moving, and without one: downhill at once.
        let (none, back, _) = climb(0.5, LeftGear::None);
        assert!(back && none < 6.0);
    }
}
