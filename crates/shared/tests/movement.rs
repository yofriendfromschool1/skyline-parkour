//! Movement tests. Every one runs the real controller against real collision
//! geometry, one fixed tick at a time.

use shared::glam::{Quat, Vec2, Vec3};
use shared::movement::*;
use shared::world::*;
use shared::{BoxWorld, SIM_DT};
use std::f32::consts::{FRAC_PI_2, PI};

struct Lab {
    world: BoxWorld,
    features: Features,
    p: PlayerSim,
    input: MoveInput,
    tune: Tuning,
    log: Vec<MoveEvent>,
    t: f32,
}

fn slab(min: [f32; 3], max: [f32; 3]) -> Solid {
    Solid::from_min_max(min.into(), max.into(), Surface::Concrete, Role::Building)
}

/// Floor whose top is y=0, running toward -Z (the direction yaw 0 faces).
fn runway(len: f32) -> Solid {
    slab([-30.0, -2.0, -len], [30.0, 0.0, 10.0])
}

impl Lab {
    fn new(solids: &[Solid], start: Vec3) -> Self {
        Self::with(solids, Features::default(), start)
    }
    fn with(solids: &[Solid], features: Features, start: Vec3) -> Self {
        for s in solids {
            assert!(s.is_valid());
        }
        let mut lab = Self {
            world: BoxWorld::new(solids),
            features,
            p: PlayerSim::new(start, 0.0),
            input: MoveInput::default(),
            tune: Tuning::default(),
            log: vec![],
            t: 0.0,
        };
        lab.run(0.1);
        lab
    }
    fn tick(&mut self) {
        self.p.step(&self.input, &self.world, &self.features, &self.tune, SIM_DT);
        self.t += SIM_DT;
        self.log.append(&mut self.p.events);
        assert!(self.p.pos.is_finite() && self.p.vel.is_finite(), "NaN in {:?}", self.p.state);
        // The invariant behind every test: the body never ends a tick inside a wall.
        assert!(
            self.world.depenetrate(self.p.capsule(), self.p.pos).length() < 0.03,
            "clipped by {} in {:?} at {}",
            self.world.depenetrate(self.p.capsule(), self.p.pos).length(),
            self.p.state,
            self.p.pos
        );
    }
    fn run(&mut self, secs: f32) {
        for _ in 0..(secs / SIM_DT).round() as usize {
            self.tick();
        }
    }
    fn until(&mut self, max: f32, mut f: impl FnMut(&PlayerSim) -> bool) -> f32 {
        let start = self.t;
        while !f(&self.p) {
            self.tick();
            assert!(self.t - start < max, "timed out in {:?} at {} vel {}", self.p.state, self.p.pos, self.p.vel);
        }
        self.t - start
    }
    fn forward(&mut self) -> &mut Self {
        self.input.wish = Vec2::Y;
        self
    }
    fn tap_jump(&mut self) {
        self.input.jump = false;
        self.tick();
        self.input.jump = true;
        self.tick();
        self.input.jump = false;
    }
    /// Press the wall-exit jump with the view turned `away` radians off the wall.
    fn kick(&mut self, yaw: f32) {
        self.input.yaw = yaw;
        self.tap_jump();
    }
    fn tricks(&self) -> Vec<Trick> {
        self.log.iter().filter_map(|e| if let MoveEvent::Trick(t) = e { Some(*t) } else { None }).collect()
    }
    fn did(&self, t: Trick) -> bool {
        self.log.contains(&MoveEvent::Trick(t))
    }
    fn full_speed(solids: &[Solid]) -> Self {
        let mut lab = Self::new(solids, Vec3::new(0.0, 0.05, 5.0));
        lab.forward().run(1.6);
        lab
    }
}

#[test]
fn sprint_ramps_up_smoothly_and_stops_quickly() {
    let mut l = Lab::new(&[runway(200.0)], Vec3::new(0.0, 0.05, 5.0));
    l.forward();
    let to_six = l.until(2.0, |p| p.speed() > 6.0);
    assert!(to_six < 0.25, "sluggish start: {to_six}");
    let to_top = l.until(3.0, |p| p.speed() > 9.7);
    assert!((0.2..1.2).contains(&to_top), "ramp took {to_top}");
    l.run(1.0);
    assert!((l.p.speed() - 9.8).abs() < 0.05, "{}", l.p.speed());
    l.input.wish = Vec2::ZERO;
    assert!(l.until(1.0, |p| p.speed() < 0.1) < 0.4);
    assert_eq!(l.p.state, MoveState::Idle);
}

#[test]
fn carving_keeps_speed() {
    let mut l = Lab::full_speed(&[runway(200.0)]);
    let before = l.p.speed();
    for _ in 0..60 {
        l.input.yaw += 45f32.to_radians() / 60.0;
        l.tick();
    }
    assert!(l.p.speed() > before * 0.95, "{} -> {}", before, l.p.speed());
}

fn jump_stats(long: bool) -> (f32, f32) {
    let mut l = Lab::full_speed(&[runway(200.0)]);
    let z0 = l.p.pos.z;
    l.input.crouch = long;
    l.input.jump = true;
    l.tick();
    l.input.jump = false;
    let mut apex = 0f32;
    while !l.p.grounded {
        l.tick();
        l.input.crouch = false;
        apex = apex.max(l.p.pos.y);
    }
    (z0 - l.p.pos.z, apex)
}

#[test]
fn jump_arcs_match_design() {
    let (d, h) = jump_stats(false);
    let (ld, lh) = jump_stats(true);
    println!("jump {d:.2} m / {h:.2} m high, long jump {ld:.2} m / {lh:.2} m high");
    assert!((6.6..8.2).contains(&d), "sprint jump {d}");
    assert!((1.3..1.7).contains(&h), "sprint apex {h}");
    assert!((8.8..11.0).contains(&ld), "long jump {ld}");
    assert!(lh < h, "long jump should be the lower arc");
}

#[test]
fn arc_height_agrees_with_ballistics() {
    let t = Tuning::default();
    let expect = t.jump_vy * t.jump_vy / (2.0 * t.gravity_up);
    let (_, h) = jump_stats(false);
    assert!((h - expect).abs() < 0.06, "{h} vs {expect}");
}

#[test]
fn coyote_time_and_jump_buffer() {
    // Coyote: jump pressed just after leaving the edge.
    let course = [slab([-5.0, -2.0, -10.0], [5.0, 0.0, 10.0]), slab([-5.0, -30.0, -60.0], [5.0, -20.0, -10.0])];
    let mut l = Lab::new(&course, Vec3::new(0.0, 0.05, 5.0));
    l.forward().until(4.0, |p| !p.grounded);
    l.run(0.07);
    l.input.jump = true;
    l.tick();
    assert!(l.p.vel.y > 7.0, "coyote jump refused: {}", l.p.vel.y);

    // Too late is too late.
    let mut l = Lab::new(&course, Vec3::new(0.0, 0.05, 5.0));
    l.forward().until(4.0, |p| !p.grounded);
    l.run(0.2);
    l.input.jump = true;
    l.tick();
    assert!(l.p.vel.y < 0.0);

    // Buffer: jump pressed shortly before touching down.
    let mut l = Lab::new(&[runway(50.0)], Vec3::new(0.0, 0.05, 0.0));
    l.tap_jump();
    l.until(1.0, |p| p.vel.y < 0.0 && p.pos.y < 0.6);
    l.input.jump = true;
    let mut again = false;
    for _ in 0..30 {
        l.tick();
        again |= l.p.vel.y > 7.0;
    }
    assert!(again, "buffered jump was dropped");
}

#[test]
fn long_jump_carries_speed_into_the_next_run() {
    let mut l = Lab::full_speed(&[runway(300.0)]);
    l.input.crouch = true;
    l.input.jump = true;
    l.tick();
    l.input.crouch = false;
    l.input.jump = false;
    l.until(2.0, |p| p.grounded);
    l.run(0.3);
    assert!(l.p.speed() > 12.5, "momentum lost on landing: {}", l.p.speed());
}

#[test]
fn air_strafe_turns_without_losing_speed() {
    let mut l = Lab::full_speed(&[runway(300.0)]);
    l.tap_jump();
    let before = l.p.speed();
    l.input.wish = Vec2::X;
    for _ in 0..60 {
        l.input.yaw -= 1.2 * SIM_DT;
        l.tick();
    }
    assert!(l.p.speed() >= before, "{before} -> {}", l.p.speed());
    assert!(l.p.speed() < 17.5, "strafing must not be unbounded");
    assert!(l.p.vel.x > 1.0, "strafe had no effect");
}

#[test]
fn vault_keeps_momentum() {
    for height in [0.6, 0.9, 1.2] {
        let ledge = slab([-5.0, 0.0, -20.6], [5.0, height, -20.0]);
        let mut l = Lab::full_speed(&[runway(200.0), ledge]);
        let before = l.p.speed();
        let t = l.until(3.0, |p| p.pos.z < -22.0);
        assert!(l.did(Trick::SpeedVault), "no vault at {height}: {:?}", l.log);
        assert!(l.p.speed() >= before * 0.97, "h={height}: {before} -> {}", l.p.speed());
        assert!(t < 2.4, "h={height}: vault stalled, {t}s");
    }
}

#[test]
fn dash_vault_is_faster_than_auto_vault() {
    let ledge = slab([-5.0, 0.0, -20.6], [5.0, 1.0, -20.0]);
    let mut l = Lab::full_speed(&[runway(200.0), ledge]);
    l.until(3.0, |p| p.state == MoveState::Vault);
    l.tap_jump();
    l.until(1.0, |p| p.state != MoveState::Vault);
    assert!(l.did(Trick::DashVault));
    assert!(l.p.speed() > 12.0, "{}", l.p.speed());
    assert!(l.p.vel.y > 3.0);
}

#[test]
fn steps_and_kerbs_do_not_interrupt_a_run() {
    let kerb = slab([-5.0, 0.0, -60.0], [5.0, 0.3, -20.0]);
    let mut l = Lab::full_speed(&[runway(200.0), kerb]);
    l.until(3.0, |p| p.pos.z < -24.0);
    assert!((l.p.pos.y - 0.3).abs() < 0.05, "{}", l.p.pos.y);
    assert!(l.p.speed() > 9.5);
}

#[test]
fn ledge_grab_pulls_up() {
    let block = slab([-5.0, 0.0, -30.0], [5.0, 2.9, -12.0]);
    let mut l = Lab::full_speed(&[runway(200.0), block]);
    l.input.jump = true;
    l.until(3.0, |p| p.grounded && p.pos.y > 2.8);
    assert!(l.did(Trick::Ledge));
}

fn wall_lab() -> Lab {
    let wall = slab([-20.0, 0.0, -14.0], [20.0, 40.0, -10.0]);
    let mut l = Lab::new(&[runway(200.0), wall], Vec3::new(0.0, 0.05, 0.0));
    l.forward();
    l.input.jump = false;
    l.until(3.0, |p| p.pos.z < -8.6);
    l.input.jump = true;
    l
}

#[test]
fn wall_climb_height() {
    let mut l = wall_lab();
    l.until(1.0, |p| p.state == MoveState::WallClimb);
    let y0 = l.p.pos.y;
    let mut peak = y0;
    for _ in 0..240 {
        l.tick();
        peak = peak.max(l.p.pos.y);
    }
    println!("wall climb gain {:.2} m", peak - y0);
    assert!((3.8..5.6).contains(&(peak - y0)), "{}", peak - y0);
    let climbs = l.log.iter().filter(|e| **e == MoveEvent::Trick(Trick::WallClimb)).count();
    assert!(climbs <= 2, "same wall climbed again without touching ground");
}

#[test]
fn climb_boost_gains_height_and_leaves_the_wall() {
    let mut l = wall_lab();
    l.until(1.0, |p| p.state == MoveState::WallClimb);
    l.run(0.6);
    let y0 = l.p.pos.y;
    l.input.yaw = PI; // turn away
    l.tap_jump();
    assert!(l.did(Trick::Wcb));
    let mut peak = y0;
    for _ in 0..60 {
        l.tick();
        peak = peak.max(l.p.pos.y);
    }
    println!("WCB gain {:.2} m", peak - y0);
    assert!((2.0..3.2).contains(&(peak - y0)), "{}", peak - y0);
    assert!(l.p.vel.z > 6.0, "not launched outward: {}", l.p.vel);
}

#[test]
fn facing_the_wall_gives_no_boost() {
    let mut l = wall_lab();
    l.until(1.0, |p| p.state == MoveState::WallClimb);
    l.run(0.4);
    l.tap_jump();
    assert!(!l.did(Trick::Wcb));
}

#[test]
fn double_wall_climb_scales_a_chimney() {
    // Two parallel walls, 4.4 m apart, nothing to stand on.
    let walls = [
        runway(200.0),
        slab([-10.0, 0.0, -14.0], [10.0, 60.0, -10.0]),
        slab([-10.0, 0.0, -5.6], [10.0, 60.0, -1.6]),
    ];
    let mut l = Lab::new(&walls, Vec3::new(0.0, 0.05, -8.0));
    l.forward();
    let mut peak = 0f32;
    let mut target = 0.0;
    for _ in 0..(9.0 / SIM_DT) as usize {
        l.input.yaw = target;
        l.input.jump = true;
        if l.p.state == MoveState::WallClimb && l.p.state_t > 0.62 {
            target = if target == 0.0 { PI } else { 0.0 };
            l.input.yaw = target;
            l.tap_jump();
            l.input.jump = true;
        }
        l.tick();
        peak = peak.max(l.p.pos.y);
        if l.p.grounded && peak > 6.0 {
            break;
        }
    }
    println!("chimney height on one stamina bar {peak:.1} m");
    assert!(l.did(Trick::DoubleWcb));
    assert!(peak > 15.0, "{peak}");
    assert!(peak < 40.0, "stamina should limit an endless climb: {peak}");
}

fn wallrun_lab(right: bool) -> Lab {
    let s: f32 = if right { 1.0 } else { -1.0 };
    let (a, b) = (s * 1.6, s * 5.0);
    let wall = slab([a.min(b), -40.0, -90.0], [a.max(b), 30.0, -6.0]);
    let floor = slab([-10.0, -2.0, -6.0], [10.0, 0.0, 14.0]);
    let pit = slab([-50.0, -42.0, -120.0], [50.0, -40.0, 20.0]);
    let mut l = Lab::new(&[wall, floor, pit], Vec3::new(0.0, 0.05, 12.0));
    l.forward().until(3.0, |p| p.pos.z < -4.4);
    l.input.yaw = -s * 0.22;
    l.input.jump = true;
    l
}

#[test]
fn wallrun_both_sides() {
    for right in [true, false] {
        let mut l = wallrun_lab(right);
        l.until(1.0, |p| p.state.is_wallrun());
        assert_eq!(l.p.state, if right { MoveState::WallrunR } else { MoveState::WallrunL });
        let (start, y0) = (l.p.pos, l.p.pos.y);
        l.input.yaw = 0.0;
        l.until(3.0, |p| !p.state.is_wallrun());
        let dist = start.z - l.p.pos.z;
        println!("wallrun {dist:.1} m, height change {:.1} m", l.p.pos.y - y0);
        assert!((14.0..20.0).contains(&dist), "{dist}");
        assert!((-3.0..1.5).contains(&(l.p.pos.y - y0)), "height change {}", l.p.pos.y - y0);
        // No re-attaching to the same facade.
        l.run(0.4);
        assert!(!l.p.state.is_wallrun());
    }
}

#[test]
fn wall_kick_launches_off_and_keeps_speed() {
    let mut l = wallrun_lab(true);
    l.until(1.0, |p| p.state.is_wallrun());
    l.input.yaw = 0.0;
    l.run(0.5);
    let before = l.p.speed();
    l.tap_jump();
    assert!(l.did(Trick::WallKick));
    assert!(l.p.vel.x < -5.0, "no push away: {}", l.p.vel);
    assert!(l.p.vel.y > 6.5);
    assert!(l.p.speed() >= before);
}

#[test]
fn wallrun_corridor_chains_between_walls() {
    // 5 m wide canyon with no floor: only alternating wallruns get across.
    let course = [
        slab([-2.5, -2.0, 0.0], [2.5, 0.0, 14.0]),
        slab([2.5, -60.0, -60.0], [8.0, 30.0, 0.0]),
        slab([-8.0, -60.0, -60.0], [-2.5, 30.0, 0.0]),
        slab([-2.5, -4.0, -60.0], [2.5, -2.0, -44.0]),
        slab([-20.0, -4.0, -140.0], [20.0, -2.0, -60.0]),
    ];
    let mut l = Lab::new(&course, Vec3::new(1.0, 0.05, 12.0));
    l.forward().until(3.0, |p| p.pos.z < 1.2);
    l.input.yaw = -0.25;
    l.input.jump = true;
    let mut kicks = 0;
    for _ in 0..(8.0 / SIM_DT) as usize {
        if l.p.state.is_wallrun() && l.p.state_t > 0.9 && l.p.pos.z > -42.0 {
            l.tap_jump();
            l.input.jump = true;
            kicks += 1;
        }
        l.tick();
        if l.p.pos.z < -46.0 && l.p.grounded {
            break;
        }
    }
    assert!(l.p.grounded && l.p.pos.y > -3.0, "fell: {} {:?}", l.p.pos, l.p.state);
    assert!(kicks >= 1);
}

#[test]
fn slide_goes_under_pipes_and_speeds_up_downhill() {
    let pipe = slab([-5.0, 1.05, -22.0], [5.0, 3.0, -20.0]);
    let mut l = Lab::full_speed(&[runway(200.0), pipe]);
    l.until(3.0, |p| p.pos.z < -17.0);
    l.input.crouch = true;
    l.until(2.0, |p| p.pos.z < -23.0);
    assert!(l.did(Trick::Slide));

    // Standing up under the pipe is refused.
    let low = slab([-5.0, 1.05, -80.0], [5.0, 3.0, -20.0]);
    let mut l = Lab::full_speed(&[runway(200.0), low]);
    l.until(3.0, |p| p.pos.z < -17.0);
    l.input.crouch = true;
    l.until(2.0, |p| p.pos.z < -21.0);
    l.input.crouch = false;
    l.run(0.5);
    assert!(l.p.capsule().height < 1.0);

    // 20 degree ramp.
    let a = 20f32.to_radians();
    let ramp = Solid::block(Vec3::new(0.0, -10.0, -30.0), Vec3::new(10.0, 1.0, 40.0), Surface::Concrete, Role::Route)
        .rotated(Quat::from_rotation_x(-a));
    let mut l = Lab::new(&[ramp], Vec3::new(0.0, -10.0 + 1.0 / a.cos() + 28.0 * a.tan() + 0.1, -2.0));
    l.forward().run(0.9);
    let v0 = l.p.vel.length();
    l.input.crouch = true;
    l.run(1.0);
    assert_eq!(l.p.state, MoveState::Slide);
    assert!(l.p.vel.length() > v0 + 3.0, "{v0} -> {}", l.p.vel.length());
}

/// Run off a ledge of height `h`; optionally press charge `lead` seconds before impact.
fn drop_from(h: f32, lead: Option<f32>, mat: bool) -> (Lab, f32) {
    let course = [slab([-5.0, -5.0, -10.0], [5.0, h, 10.0]), slab([-50.0, -5.0, -200.0], [50.0, 0.0, -10.0])];
    let mats = if mat { vec![LandingMat { pos: Vec3::new(0.0, 0.0, -40.0), half: Vec2::new(20.0, 30.0) }] } else { vec![] };
    let mut l = Lab::with(&course, Features::new(vec![], mats, vec![]), Vec3::new(0.0, h + 0.05, 8.0));
    l.forward().until(4.0, |p| !p.grounded);
    let before = l.p.speed();
    let tune = l.tune;
    l.until(8.0, |p| {
        let left = p.pos.y;
        p.grounded || lead.is_some_and(|lead| left / -p.vel.y.min(-0.1) < lead && tune.lethal_impact > 0.0)
    });
    if lead.is_some() {
        l.input.charge = true;
        l.until(1.0, |p| p.grounded);
    }
    l.run(0.15);
    (l, before)
}

#[test]
fn roll_cancels_damage_and_keeps_speed() {
    let (l, before) = drop_from(12.0, Some(0.15), false);
    assert!(l.did(Trick::Roll), "{:?}", l.log);
    assert_eq!(l.p.health, 100.0);
    assert!(l.p.speed() >= before, "{before} -> {}", l.p.speed());
}

#[test]
fn missed_roll_staggers() {
    let (l, before) = drop_from(12.0, None, false);
    assert_eq!(l.p.state, MoveState::Stagger);
    assert!(l.p.health < 80.0 && l.p.health > 0.0, "{}", l.p.health);
    assert!(l.p.speed() < before * 0.4);
}

#[test]
fn roll_pressed_just_after_touchdown_still_counts() {
    let (mut l, _) = drop_from(12.0, None, false);
    assert!(!l.did(Trick::Roll));
    // Same drop, charge 50 ms after impact.
    let course = [slab([-5.0, -20.0, -10.0], [5.0, 0.0, 10.0]), slab([-50.0, -20.0, -200.0], [50.0, -12.0, -10.0])];
    l = Lab::new(&course, Vec3::new(0.0, 0.05, 8.0));
    l.forward().until(4.0, |p| !p.grounded);
    l.until(3.0, |p| p.grounded);
    l.run(0.05);
    l.input.charge = true;
    l.run(0.1);
    assert!(l.did(Trick::Roll));
    assert_eq!(l.p.health, 100.0);
}

#[test]
fn holding_charge_all_the_way_down_is_not_a_roll() {
    let (l, _) = drop_from(16.0, Some(0.9), false);
    assert!(!l.did(Trick::Roll));
    assert!(l.p.health < 100.0);
}

#[test]
fn lethal_drop_respawns_on_last_safe_roof() {
    let (mut l, _) = drop_from(30.0, None, false);
    assert!(l.log.contains(&MoveEvent::Died));
    assert_eq!(l.p.state, MoveState::Dead);
    l.input = MoveInput::default();
    l.run(1.6);
    assert!(l.log.contains(&MoveEvent::Respawned));
    assert_eq!(l.p.health, 100.0);
    assert!(l.p.pos.y > 29.5, "{}", l.p.pos);
}

#[test]
fn landing_mat_makes_any_drop_safe() {
    let (l, _) = drop_from(60.0, None, true);
    assert_eq!(l.p.health, 100.0);
    assert!(l.log.contains(&MoveEvent::MatLanding));
}

#[test]
fn springboard_reaches_design_height() {
    let pad = Pad { pos: Vec3::new(0.0, 0.0, -5.0), radius: 1.2, launch: Vec3::new(0.0, 18.0, 0.0) };
    let mut l = Lab::with(&[runway(100.0)], Features::new(vec![pad], vec![], vec![]), Vec3::new(0.0, 0.05, 5.0));
    l.forward().until(3.0, |p| p.vel.y > 10.0);
    let mut peak = 0f32;
    l.until(3.0, |p| {
        peak = peak.max(p.pos.y);
        p.vel.y < 0.0
    });
    assert!((peak - 8.1).abs() < 0.3, "{peak}");
    assert!(l.p.speed() > 7.0, "forward speed lost");
}

#[test]
fn zipline_carries_and_releases() {
    let zip = Zipline { a: Vec3::new(0.0, 2.6, -8.0), b: Vec3::new(0.0, -14.0, -90.0) };
    let course = [slab([-5.0, -2.0, -9.0], [5.0, 0.0, 10.0]), slab([-9.0, -20.0, -130.0], [9.0, -18.0, -80.0])];
    let mut l = Lab::with(&course, Features::new(vec![], vec![], vec![zip]), Vec3::new(0.0, 0.05, 6.0));
    l.forward().until(3.0, |p| p.pos.z < -5.5);
    l.tap_jump();
    l.until(2.0, |p| p.state == MoveState::Zipline);
    l.until(8.0, |p| p.state != MoveState::Zipline);
    assert!(l.p.pos.z < -84.0, "fell off early at {}", l.p.pos);
    l.until(3.0, |p| p.grounded);
    assert_eq!(l.p.health, 100.0);
}

#[test]
fn hook_swings_and_flings() {
    let beam = slab([-10.0, 18.0, -30.0], [10.0, 20.0, -24.0]);
    let course = [slab([-5.0, -2.0, -8.0], [5.0, 0.0, 10.0]), beam, slab([-50.0, -42.0, -200.0], [50.0, -40.0, 50.0])];
    let mut l = Lab::new(&course, Vec3::new(0.0, 0.05, 6.0));
    l.p.gear = Gear::Hook;
    l.forward().until(3.0, |p| p.pos.z < -7.0);
    l.tap_jump();
    l.input.pitch = 0.75;
    l.run(0.2);
    l.input.left = true;
    l.tick();
    assert_eq!(l.p.state, MoveState::Swing, "{:?}", l.log);
    l.run(1.2);
    l.input.left = false;
    l.run(0.05);
    assert_eq!(l.p.state, MoveState::Air);
    assert!(l.p.vel.length() > 10.0 && l.p.pos.y > -8.0, "{} {}", l.p.pos, l.p.vel);
}

#[test]
fn mag_glove_climbs_higher() {
    let climb = |gear| {
        let mut l = wall_lab();
        l.p.gear = gear;
        let mut peak = 0f32;
        for _ in 0..360 {
            l.tick();
            peak = peak.max(l.p.pos.y);
        }
        peak
    };
    assert!(climb(Gear::MagGlove) > climb(Gear::None) + 3.0);
}

#[test]
fn flow_rewards_variety_and_decays() {
    let solids = [runway(900.0), slab([-5.0, 0.0, -20.6], [5.0, 1.0, -20.0]), slab([-5.0, 0.0, -60.6], [5.0, 1.0, -60.0])];
    let mut l = Lab::full_speed(&solids);
    l.until(3.0, |p| p.pos.z < -24.0);
    l.input.crouch = true;
    l.tick();
    l.run(0.3);
    l.input.jump = true;
    l.tick();
    l.input = MoveInput { wish: Vec2::Y, ..Default::default() };
    assert!(l.did(Trick::LongJump) && l.did(Trick::SpeedVault) && l.did(Trick::Slide));
    assert!(l.p.flow.meter > 30.0 && l.p.flow.chain >= 3);
    l.until(18.0, |p| p.flow.chain == 0);
    assert_eq!(l.p.flow.chain, 0);
}

#[test]
fn no_wall_clipping_at_any_speed_or_angle() {
    // `Lab::tick` asserts zero penetration, so this only has to be nasty.
    let mut solids = vec![runway(60.0)];
    for i in 0..14 {
        let a = i as f32 * 0.9;
        let c = Vec3::new(a.sin() * (4.0 + i as f32), 2.0, -10.0 - a.cos() * 9.0);
        solids.push(
            Solid::block(c, Vec3::new(1.6, 2.5 + (i % 3) as f32, 0.15), Surface::Concrete, Role::Prop)
                .rotated(Quat::from_rotation_y(a * 1.7)),
        );
    }
    solids.push(slab([-31.0, 0.0, -61.0], [31.0, 30.0, -60.0]));
    solids.push(slab([-31.0, 0.0, -61.0], [-30.0, 30.0, 11.0]));
    solids.push(slab([30.0, 0.0, -61.0], [31.0, 30.0, 11.0]));
    solids.push(slab([-31.0, 0.0, 10.0], [31.0, 30.0, 11.0]));
    let mut rng = shared::rng::Rng::new(99);
    for run in 0..12 {
        let mut l = Lab::new(&solids, Vec3::new(0.0, 0.05, 2.0));
        for _ in 0..80 {
            l.input = MoveInput {
                wish: Vec2::new(rng.range(-0.6, 0.6), 1.0),
                yaw: rng.range(-PI, PI),
                pitch: 0.2,
                jump: rng.chance(0.6),
                crouch: rng.chance(0.3),
                ..Default::default()
            };
            if rng.chance(0.15) {
                l.p.vel += look_flat(l.input.yaw) * 45.0;
            }
            l.run(0.1);
        }
        assert!(l.p.pos.y > -1.0 && l.p.pos.x.abs() < 31.0 && l.p.pos.z > -61.0, "run {run} escaped to {}", l.p.pos);
    }
}

#[test]
fn same_input_same_result() {
    let run = || {
        let mut l = wallrun_lab(true);
        l.run(2.0);
        (l.p.pos, l.p.vel)
    };
    assert_eq!(run(), run());
}

#[test]
fn rotate_helpers_agree_with_camera_convention() {
    assert!(look_flat(0.0).abs_diff_eq(Vec3::NEG_Z, 1e-6));
    assert!(look_flat(FRAC_PI_2).abs_diff_eq(Vec3::NEG_X, 1e-6));
    for y in [-3.0, -1.0, 0.0, 0.5, 2.0] {
        assert!((yaw_of(look_flat(y)) - y).abs() < 1e-5);
    }
}

// --- advanced techniques -----------------------------------------------------

#[test]
fn static_long_jump_bursts_from_standing() {
    let mut l = Lab::new(&[runway(200.0)], Vec3::new(0.0, 0.05, 0.0));
    assert!(l.p.speed() < 0.1);
    l.input.charge = true;
    l.input.wish = Vec2::Y;
    let z0 = l.p.pos.z;
    l.input.jump = true;
    l.tick();
    l.input.jump = false;
    assert!(l.did(Trick::Slj) && !l.did(Trick::LongJump));
    assert!(l.p.speed() > 12.0, "SLJ gave {}", l.p.speed());
    l.until(2.0, |p| p.grounded);
    let slj = z0 - l.p.pos.z;

    // The same jump without charge, for scale.
    let mut n = Lab::new(&[runway(200.0)], Vec3::new(0.0, 0.05, 0.0));
    n.input.wish = Vec2::Y;
    n.tap_jump();
    n.until(2.0, |p| p.grounded);
    println!("standing jump {:.1} m, static long jump {slj:.1} m", -n.p.pos.z);
    assert!(slj > 7.0 && slj > -n.p.pos.z * 1.8);
}

#[test]
fn coil_lifts_the_feet_without_moving_the_head() {
    let run = |coil: bool| {
        let mut l = Lab::full_speed(&[runway(200.0)]);
        l.tap_jump();
        l.run(0.15);
        l.input.crouch = coil;
        let (mut feet, mut head) = (0f32, 0f32);
        while !l.p.grounded {
            l.tick();
            feet = feet.max(l.p.pos.y);
            head = head.max(l.p.pos.y + l.p.capsule().height);
        }
        (feet, head, l)
    };
    let (feet, head, plain) = run(false);
    let (cfeet, chead, coiled) = run(true);
    println!("feet clear {feet:.2} m, coiled {cfeet:.2} m");
    assert!(coiled.did(Trick::Coil) && !plain.did(Trick::Coil));
    assert!((cfeet - feet - TUCK).abs() < 0.05);
    assert!((head - chead).abs() < 0.05);
    // Held through the landing it becomes a slide.
    assert!(coiled.did(Trick::Slide));
}

#[test]
fn coil_is_once_per_jump_and_cannot_unfold_into_a_floor() {
    let mut l = Lab::full_speed(&[runway(200.0)]);
    l.tap_jump();
    for _ in 0..4 {
        l.input.crouch = true;
        l.run(0.05);
        l.input.crouch = false;
        l.run(0.05);
    }
    l.until(1.0, |p| p.grounded);
    assert_eq!(l.tricks().iter().filter(|t| **t == Trick::Coil).count(), 1);
}

/// Wallrun on the right, then exit after `hold` seconds looking `away` from it.
fn dash_after(hold: f32, away: f32, prepare: impl Fn(&mut Lab)) -> (Lab, f32, f32) {
    let mut l = wallrun_lab(true);
    prepare(&mut l);
    l.until(2.0, |p| p.state.is_wallrun());
    l.input.yaw = 0.0;
    l.run(hold);
    let before = l.p.speed();
    l.kick(away);
    let after = l.p.speed();
    (l, before, after)
}

#[test]
fn wallrun_dash_needs_the_window_and_the_turn() {
    let (l, before, after) = dash_after(0.35, 0.45, |_| ());
    println!("wallrun dash {before:.1} -> {after:.1} m/s");
    assert!(l.did(Trick::WallrunDash) && !l.did(Trick::WallKick));
    assert!(after - before > 3.8, "{before} -> {after}");
    assert!(l.p.vel.y < 4.5, "a dash is flat, not a jump");
    assert!(l.p.vel.x < -4.0, "must leave the wall");
    // Too late, or without turning out: an ordinary kick.
    for (hold, away) in [(0.95, 0.45), (0.35, 0.0)] {
        let (l, before, after) = dash_after(hold, away, |_| ());
        assert!(l.did(Trick::WallKick) && !l.did(Trick::WallrunDash), "hold {hold}, away {away}");
        assert!(after - before < 2.6, "kick gained {}", after - before);
    }
}

#[test]
fn drop_dash_turns_the_fall_into_speed() {
    // Launch pad 9 m above the wall's lower part: fall first, then connect.
    let wall = slab([1.6, -60.0, -120.0], [5.0, 30.0, -10.0]);
    let floor = slab([-10.0, -2.0, -6.0], [10.0, 0.0, 14.0]);
    let mut l = Lab::new(&[wall, floor], Vec3::new(0.6, 0.05, -4.0));
    l.input.wish = Vec2::Y;
    l.input.charge = true;
    l.tap_jump();
    l.input.charge = false;
    assert!(l.did(Trick::Slj));
    // Stay off the wall until falling near the cutoff.
    l.until(3.0, |p| p.vel.y < -11.0);
    l.input.yaw = -0.2;
    l.input.jump = true;
    l.until(1.0, |p| p.state.is_wallrun());
    l.input.yaw = 0.0;
    l.run(0.35);
    let before = l.p.speed();
    l.kick(0.45);
    let after = l.p.speed();
    println!("drop dash {before:.1} -> {after:.1} m/s");
    assert!(l.did(Trick::DropDash), "{:?}", l.tricks());
    let (_, b, a) = dash_after(0.35, 0.45, |_| ());
    assert!(after - before > (a - b) + 1.0, "no better than a plain dash: {} vs {}", after - before, a - b);
}

#[test]
fn falling_past_the_cutoff_cannot_start_a_wallrun() {
    let wall = slab([1.6, -90.0, -160.0], [5.0, 30.0, -10.0]);
    let floor = slab([-10.0, -2.0, -6.0], [10.0, 0.0, 14.0]);
    let mut l = Lab::new(&[wall, floor], Vec3::new(0.6, 0.05, -4.0));
    l.input.wish = Vec2::Y;
    l.input.charge = true;
    l.tap_jump();
    l.until(3.0, |p| p.vel.y < -16.0);
    l.input.yaw = -0.2;
    l.input.jump = true;
    l.run(0.2);
    assert!(!l.did(Trick::Wallrun));
}

#[test]
fn coil_dash_beats_a_plain_dash() {
    // Hop, coil, land, long jump out of it, wallrun, dash.
    let wall = slab([1.6, -40.0, -120.0], [5.0, 30.0, -6.0]);
    let floor = slab([-10.0, -2.0, -6.0], [10.0, 0.0, 40.0]);
    let pit = slab([-50.0, -42.0, -160.0], [50.0, -40.0, 20.0]);
    let mut l = Lab::new(&[wall, floor, pit], Vec3::new(0.0, 0.05, 30.0));
    l.forward().run(1.3);
    l.tap_jump();
    l.run(0.3);
    l.input.crouch = true;
    l.run(0.1);
    l.input.crouch = false;
    l.until(1.0, |p| p.grounded);
    assert!(l.did(Trick::Coil));
    l.until(3.0, |p| p.pos.z < -4.6 || p.pos.z < 1.0);
    l.input.charge = true;
    l.input.yaw = -0.1;
    l.tap_jump();
    l.input.charge = false;
    assert!(l.did(Trick::LongJump), "{:?}", l.tricks());
    l.input.jump = true;
    l.until(2.0, |p| p.state.is_wallrun());
    l.input.yaw = 0.0;
    l.run(0.3);
    let before = l.p.speed();
    l.kick(0.45);
    println!("coil dash {before:.1} -> {:.1} m/s", l.p.speed());
    assert!(l.did(Trick::CoilDash), "{:?}", l.tricks());
    assert!(l.p.speed() > 18.5);
}

#[test]
fn springboard_dash_trades_height_for_distance() {
    let run = |charge: bool| {
        let pad = Pad { pos: Vec3::new(0.0, 0.0, -5.0), radius: 1.2, launch: Vec3::new(0.0, 18.0, 0.0) };
        let mut l = Lab::with(&[runway(200.0)], Features::new(vec![pad], vec![], vec![]), Vec3::new(0.0, 0.05, 5.0));
        l.forward();
        l.input.charge = charge;
        l.until(3.0, |p| p.vel.y > 6.0);
        l
    };
    let (up, out) = (run(false), run(true));
    println!("springboard {:.1} m/s, dash {:.1} m/s", up.p.speed(), out.p.speed());
    assert!(up.did(Trick::Springboard) && out.did(Trick::SpringboardDash));
    assert!(out.p.speed() > up.p.speed() + 5.0 && out.p.vel.y < up.p.vel.y * 0.65);
}

/// Roof 20 m up whose +X edge can be dropped from; street 6 m below the hang.
fn dropdown_lab() -> Lab {
    let course = [
        slab([-12.0, 0.0, -80.0], [0.0, 20.0, 80.0]),
        slab([0.0, 0.0, -80.0], [14.0, 13.0, 80.0]),
        // Rail across the landing strip.
        slab([0.0, 13.0, 22.0], [14.0, 13.9, 22.4]),
    ];
    let mut l = Lab::new(&course, Vec3::new(-1.6, 20.05, 0.0));
    // Face the roof, back over the edge with crouch held.
    l.input.yaw = FRAC_PI_2;
    l.input.wish = Vec2::new(0.0, -1.0);
    l.input.crouch = true;
    l.until(2.0, |p| p.state == MoveState::Hang);
    l.input.wish = Vec2::ZERO;
    l
}

#[test]
fn dropdown_hangs_from_the_edge_and_lets_go() {
    let mut l = dropdown_lab();
    assert!(l.did(Trick::Dropdown));
    assert!((l.p.pos.y - 18.14).abs() < 0.1 && l.p.pos.x > 0.3, "{}", l.p.pos);
    // Hangs as long as crouch is held.
    l.run(1.0);
    assert_eq!(l.p.state, MoveState::Hang);
    // Jump while facing the wall climbs back up.
    l.input.wish = Vec2::Y;
    l.tap_jump();
    l.until(2.0, |p| p.grounded);
    assert!(l.p.pos.y > 19.9, "{}", l.p.pos);
    // Letting go drops beside the wall.
    let mut l = dropdown_lab();
    l.input.crouch = false;
    l.until(1.0, |p| p.state == MoveState::Air);
    assert!(l.p.pos.x < 0.6 && l.p.vel.y < 0.0);
}

#[test]
fn backing_up_without_crouch_never_grabs_the_edge() {
    let mut l = Lab::new(&[slab([-12.0, 0.0, -80.0], [0.0, 20.0, 80.0])], Vec3::new(-1.6, 20.05, 0.0));
    l.input.yaw = FRAC_PI_2;
    l.input.wish = Vec2::new(0.0, -1.0);
    l.run(0.6);
    assert!(!l.did(Trick::Dropdown));
}

#[test]
fn dropdown_speed_vault_dash_chain() {
    // Dropdown -> SLJ -> wallrun -> quickturn -> dash -> roll -> speed vault -> slide.
    let mut l = dropdown_lab();
    l.input.yaw = -0.35; // along the wall toward -Z, a little outward
    l.input.wish = Vec2::Y;
    l.input.charge = true;
    l.tap_jump();
    l.input.charge = false;
    l.input.crouch = false;
    assert!(l.did(Trick::Slj), "{:?}", l.tricks());
    l.input.yaw = 0.30;
    l.input.jump = true;
    l.until(2.0, |p| p.state == MoveState::WallrunL);
    l.input.yaw = 0.0;
    l.run(0.3);
    assert_eq!(l.p.state, MoveState::WallrunL, "{} {}", l.p.pos, l.p.vel);
    // Quickturn: same wall, other hand, other way.
    l.input.yaw = PI;
    l.input.quickturn = true;
    l.tick();
    l.input.quickturn = false;
    assert_eq!(l.p.state, MoveState::WallrunR);
    assert!(l.p.vel.z > 9.0, "{}", l.p.vel);
    l.run(0.35);
    l.kick(PI + 0.4);
    let dash = l.p.speed();
    assert!(l.did(Trick::WallrunDash), "{:?}", l.tricks());
    l.input.yaw = PI;
    l.until(3.0, |p| p.vel.y < -14.5);
    l.input.charge = true;
    l.until(3.0, |p| p.grounded);
    l.input.charge = false;
    assert!(l.did(Trick::Roll));
    l.until(3.0, |p| p.state == MoveState::Vault);
    l.input.crouch = true;
    l.until(2.0, |p| p.state == MoveState::Slide);
    println!("chain {:?}: dash {dash:.1}, slide {:.1} m/s", l.tricks(), l.p.speed());
    assert!(l.did(Trick::DropdownDash) && l.did(Trick::Slide));
    assert!(l.p.speed() > dash, "the chain must end faster than its dash");
}

#[test]
fn double_wallrun_works_once_per_side() {
    let mut l = wallrun_lab(true);
    l.until(2.0, |p| p.state == MoveState::WallrunR);
    l.input.yaw = 0.0;
    l.run(0.4);
    let speed = l.p.speed();
    let flip = |l: &mut Lab, yaw: f32| {
        l.input.yaw = yaw;
        l.input.quickturn = true;
        l.tick();
        l.input.quickturn = false;
    };
    flip(&mut l, PI);
    assert_eq!(l.p.state, MoveState::WallrunL, "quickturn swaps the wall to the other side");
    assert!(l.p.vel.z > speed * 0.95, "{}", l.p.vel);
    // Both sides of this wall are used now.
    l.run(0.4);
    flip(&mut l, 0.0);
    l.run(0.4);
    assert!(!l.p.state.is_wallrun(), "endless back and forth on one wall");
    assert_eq!(l.tricks().iter().filter(|t| **t == Trick::DoubleWallrun).count(), 1);
}

#[test]
fn landing_frees_both_wallrun_sides() {
    let wall = slab([1.6, 0.0, -300.0], [5.0, 30.0, 0.0]);
    let mut l = Lab::new(&[runway(300.0), wall], Vec3::new(0.0, 0.05, 6.0));
    l.forward().run(1.0);
    let mut runs = 0;
    for _ in 0..3 {
        l.input.yaw = -0.15;
        l.tap_jump();
        l.input.jump = true;
        l.until(2.0, |p| p.state.is_wallrun());
        runs += 1;
        l.input.yaw = 0.0;
        l.input.jump = false;
        l.until(4.0, |p| p.grounded);
        l.run(0.1);
    }
    assert_eq!(runs, 3);
}

#[test]
fn speed_vault_kicks_into_a_slide_and_slow_vaults_do_not() {
    let rail = slab([-5.0, 0.0, -20.4], [5.0, 0.9, -20.0]);
    let mut l = Lab::full_speed(&[runway(200.0), rail]);
    let before = l.p.speed();
    l.until(3.0, |p| p.state == MoveState::Vault);
    l.input.crouch = true;
    l.until(1.0, |p| p.state == MoveState::Slide);
    println!("speed vault into slide {before:.1} -> {:.1} m/s", l.p.speed());
    assert!(l.did(Trick::SpeedVault) && l.did(Trick::Slide));
    assert!(l.p.speed() > before + 3.5);

    let mut l = Lab::new(&[runway(200.0), rail], Vec3::new(0.0, 0.05, -18.9));
    l.forward().until(2.0, |p| p.state == MoveState::Vault);
    assert!(l.did(Trick::Vault) && !l.did(Trick::SpeedVault), "{:?} at {}", l.tricks(), l.p.speed());
}

#[test]
fn dash_chains_are_never_clamped() {
    // Rails every 14 m: vault, slide, vault, slide. Speed only goes up.
    let mut solids = vec![runway(400.0)];
    for i in 0..9 {
        let z = -20.0 - 15.0 * i as f32;
        solids.push(slab([-5.0, 0.0, z - 0.3], [5.0, 0.9, z]));
    }
    let mut l = Lab::full_speed(&solids);
    let mut peak = 0f32;
    let mut at_vaults = vec![];
    let mut last = MoveState::Idle;
    while l.p.pos.z > -150.0 {
        l.input.crouch = l.p.state == MoveState::Vault || (l.p.state == MoveState::Slide && l.p.state_t < 0.3);
        l.tick();
        peak = peak.max(l.p.speed());
        if l.p.state == MoveState::Vault && last != MoveState::Vault {
            at_vaults.push(l.p.speed());
        }
        last = l.p.state;
        assert!(l.t < 30.0, "stuck at {}", l.p.pos);
    }
    println!("vault speeds {at_vaults:.1?}, peak {peak:.1}");
    assert!(peak > 18.0, "{peak}");
    assert!(at_vaults.windows(2).all(|w| w[1] > w[0] - 0.4), "{at_vaults:.1?}");

    // And a very fast slide is not cut down to size.
    let mut l = Lab::full_speed(&[runway(400.0)]);
    l.p.vel = Vec3::NEG_Z * 34.0;
    l.input.crouch = true;
    l.run(0.3);
    assert!(l.p.speed() > 32.0, "{}", l.p.speed());
}

#[test]
fn repeating_long_jumps_is_not_a_speed_exploit() {
    let mut l = Lab::full_speed(&[runway(900.0)]);
    l.input.charge = true;
    for _ in 0..12 {
        l.until(2.0, |p| p.grounded);
        l.tap_jump();
    }
    assert!(l.p.speed() < 18.5, "{}", l.p.speed());
}

#[test]
fn clean_climb_boost_rewards_the_flick() {
    let boost = |delay: f32| {
        let mut l = wall_lab();
        l.until(1.0, |p| p.state == MoveState::WallClimb);
        l.run(0.35);
        l.input.yaw = PI;
        l.run(delay);
        let cue = l.p.boost_cue(&l.tune).expect("ready to boost");
        let stamina = l.p.stamina;
        l.tap_jump();
        assert!(l.did(Trick::Wcb));
        (l.p.vel.y, l.log.contains(&MoveEvent::Clean), cue, stamina - l.p.stamina)
    };
    let (fast, clean, cue, cost) = boost(0.03);
    let (slow, late, faded, late_cost) = boost(0.32);
    println!("boost {fast:.2} m/s clean, {slow:.2} m/s late");
    assert!(clean && !late);
    assert!(fast > slow + 0.5);
    assert!(cue > 0.6 && faded == 0.0);
    assert!(cost < late_cost, "clean boosts cost less");
}

#[test]
fn charge_raises_top_speed_at_a_stamina_cost() {
    let mut l = Lab::full_speed(&[runway(600.0)]);
    l.input.charge = true;
    l.run(2.0);
    assert!((l.p.speed() - 10.7).abs() < 0.1, "{}", l.p.speed());
    assert!(l.p.stamina < 0.95);
}

#[test]
fn combos_bank_their_score_when_they_end() {
    let mut l = Lab::full_speed(&[runway(900.0)]);
    l.input.charge = true;
    l.tap_jump();
    l.input.charge = false;
    l.until(12.0, |p| p.flow.chain == 0);
    let banked = l.log.iter().find_map(|e| if let MoveEvent::Banked { score, chain } = e { Some((*score, *chain)) } else { None });
    assert_eq!(banked, Some((25.0, 1)));
}
