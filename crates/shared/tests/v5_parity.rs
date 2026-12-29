//! The fifth round of rules, each with its numbers: roll timing in milliseconds, hurt
//! legs, air drag, slide stamina, speed vaults that add nothing, jumps off edges and at
//! speed, what falls cost, and the winch.

mod common;
use common::*;
use shared::SIM_DT;
use shared::glam::{Vec2, Vec3};
use shared::loadout::*;
use shared::movement::*;
use shared::world::*;

const FLOOR: f32 = 20.0;

/// The limit on speed off, or on.
fn free(l: &mut Lab, uncapped: bool) {
    if uncapped {
        l.p.loadout.back = BackGear::Uncapper;
        l.tick();
        l.p.uncapped = true;
    }
}

fn flat(v: Vec3) -> f32 {
    Vec3::new(v.x, 0.0, v.z).length()
}

/// Fall from `h` metres at `speed`, pressing Down `lead` seconds before the ground (after
/// it, below zero), and what came of it a moment later.
fn fall(h: f32, speed: f32, lead: Option<f32>, worn: Loadout) -> Lab {
    let mut l = Lab::new(&[slab([-60.0, FLOOR - 2.0, -260.0], [60.0, FLOOR, 60.0])], Vec3::new(0.0, FLOOR + 1.0, 0.0));
    l.p.loadout = worn;
    l.p.teleport(Vec3::new(0.0, FLOOR + h, 0.0), 0.0);
    l.p.vel = Vec3::new(0.0, 0.0, -speed);
    l.log.clear();
    l.input.wish = Vec2::Y;
    // Seconds until touchdown, exactly as the controller falls.
    let g = l.tune.gravity_down;
    let press = lead.map(|t| (2.0 * h / g).sqrt() - t);
    let mut t = 0.0;
    while t < (2.0 * h / g).sqrt() + 0.35 {
        l.input.down = press.is_some_and(|p| t >= p && t < p + 0.05);
        l.tick();
        t += SIM_DT;
    }
    l
}

fn hurt(l: &Lab) -> f32 {
    l.log.iter().filter_map(|e| if let MoveEvent::HardLanding { damage } = e { Some(*damage) } else { None }).sum()
}

fn rolled(l: &Lab) -> RollTime {
    l.log.iter().find_map(|e| if let MoveEvent::Rolled(r) = e { Some(*r) } else { None }).unwrap_or_else(|| panic!("no roll: {:?}", l.log))
}

// --- falls ----------------------------------------------------------------------------

#[test]
fn unrolled_falls_hurt_from_thirteen_metres_and_kill_at_thirty_two() {
    for h in [3.0, 8.0, 12.0] {
        assert_eq!(hurt(&fall(h, 6.0, None, Loadout::default())), 0.0, "{h} m");
    }
    let costs: Vec<f32> = [14.0, 18.0, 22.0, 26.0, 30.0].iter().map(|h| hurt(&fall(*h, 6.0, None, Loadout::default()))).collect();
    assert!((3.0..9.0).contains(&costs[0]) && (85.0..97.0).contains(&costs[4]), "{costs:?}");
    assert!(costs.windows(2).all(|w| w[1] > w[0] + 15.0), "the higher the worse: {costs:?}");
    for h in [32.5, 40.0, 60.0] {
        assert!(fall(h, 6.0, None, Loadout::default()).log.contains(&MoveEvent::Died), "{h} m is survived without anything done about it");
    }
}

#[test]
fn rolls_are_worth_what_their_timing_is_worth() {
    // At twenty-eight metres a fall costs eighty-one.
    let at = |ms: f32| {
        let l = fall(28.0, 9.0, Some(ms / 1000.0), Loadout::default());
        (rolled(&l), hurt(&l), flat(l.p.vel))
    };
    for ms in [10.0, 50.0, 100.0] {
        let (r, cost, speed) = at(ms);
        assert_eq!((r.grade, cost), (RollGrade::Crisp, 0.0), "{ms} ms");
        assert!((r.lead * 1000.0 - ms).abs() < 12.5, "read {:.0} ms for {ms}", r.lead * 1000.0);
        assert!(speed > 9.0, "{ms} ms: all the pace is carried on, not {speed}");
    }
    // From there on it gets worse and worse, without a step in it.
    let mut before = 0.0;
    for ms in [130.0, 170.0, 210.0, 250.0, 290.0, 330.0, 360.0] {
        let (r, cost, _) = at(ms);
        assert_eq!(r.grade, RollGrade::Early, "{ms} ms");
        assert!(cost > before && cost < before + 22.0, "{ms} ms costs {cost}, a little sooner {before}");
        before = cost;
    }
    assert!(before > 70.0, "360 ms is nearly no roll: {before}");
    // Way too early is none at all.
    let l = fall(28.0, 9.0, Some(0.45), Loadout::default());
    assert!(!l.did(Trick::Roll) && (hurt(&l) - 81.0).abs() < 3.0, "{} {:?}", hurt(&l), l.tricks());
    // Just after the ground is late: it helps, but not much.
    let l = fall(28.0, 9.0, Some(-0.03), Loadout::default());
    assert_eq!(rolled(&l).grade, RollGrade::Late);
    assert!((25.0..65.0).contains(&hurt(&l)), "{}", hurt(&l));
}

#[test]
fn an_early_roll_costs_more_the_further_the_fall_and_some_pace_with_it() {
    let costs: Vec<f32> = [16.0, 20.0, 24.0, 28.0].iter().map(|h| hurt(&fall(*h, 9.0, Some(0.24), Loadout::default()))).collect();
    assert!(costs.windows(2).all(|w| w[1] > w[0] + 4.0) && costs[0] > 2.0, "{costs:?}");
    let (crisp, early) = (fall(28.0, 9.0, Some(0.05), Loadout::default()), fall(28.0, 9.0, Some(0.30), Loadout::default()));
    assert!(flat(crisp.p.vel) > flat(early.p.vel) + 2.5, "{} {}", flat(crisp.p.vel), flat(early.p.vel));
    // Where nothing hurts, being early costs nothing either.
    let l = fall(8.0, 9.0, Some(0.24), Loadout::default());
    assert!(l.did(Trick::Roll) && hurt(&l) == 0.0 && flat(l.p.vel) > 9.0, "{}", flat(l.p.vel));
}

#[test]
fn no_roll_is_good_enough_for_fifty_metres_but_boots_and_drops_still_count() {
    let crisp = |h: f32, worn: Loadout| fall(h, 6.0, Some(0.05), worn);
    let (a, b) = (hurt(&crisp(36.0, Loadout::default())), hurt(&crisp(44.0, Loadout::default())));
    assert!((15.0..35.0).contains(&a) && (55.0..80.0).contains(&b), "beyond what kills, even a perfect roll hurts: {a} {b}");
    assert!(crisp(51.0, Loadout::default()).log.contains(&MoveEvent::Died));
    let boots = Loadout { leg: LegGear::Impact, ..Default::default() };
    assert!(hurt(&crisp(51.0, boots)) < 65.0, "nine metres off for the boots");
    assert_eq!(hurt(&fall(21.0, 6.0, None, boots)), 0.0);
}

#[test]
fn the_danger_bar_runs_out_where_falls_start_to_kill() {
    let mut l = midair(&[], Vec3::new(0.0, 400.0, 0.0), Vec3::ZERO);
    let (mut last, mut shown) = (None, 0);
    for _ in 0..(2.4 / SIM_DT) as usize {
        l.tick();
        let (bar, v) = (l.p.fall_bar(&l.tune), -l.p.vel.y);
        assert_eq!(bar.is_some(), v > l.tune.safe_impact, "at {v} m/s");
        if let (Some(b), Some(was)) = (bar, last) {
            assert!(b <= was, "it only drains");
        }
        if let Some(b) = bar {
            assert_eq!(b == 0.0, v >= l.tune.lethal_impact, "at {v} m/s {b}");
            shown += 1;
        }
        last = bar;
    }
    assert!(shown > 60 && last == Some(0.0));
    assert_eq!(fall(8.0, 0.0, None, Loadout::default()).p.fall_bar(&Tuning::default()), None, "nothing on the ground");
}

// --- hurt legs --------------------------------------------------------------------------

#[test]
fn hurt_legs_are_slow_until_they_heal() {
    let pace = |health: f32| {
        let mut l = Lab::full_speed(&[runway(300.0)]);
        l.p.strike(100.0 - health);
        l.run(0.9);
        l.p.speed()
    };
    let (whole, half, low) = (pace(100.0), pace(50.0), pace(12.0));
    assert!((whole - 10.7).abs() < 0.2, "{whole}");
    assert!((half / whole - 0.75).abs() < 0.03 && (low / whole - 0.56).abs() < 0.03, "{half} {low} of {whole}");
    // Slowly, not in one step.
    let mut l = Lab::full_speed(&[runway(300.0)]);
    l.p.strike(80.0);
    let mut was = l.p.speed();
    for _ in 0..60 {
        l.tick();
        assert!(was - l.p.speed() < 0.35, "{was} then {}", l.p.speed());
        was = l.p.speed();
    }
    // It takes three seconds to begin healing, and is all over after a dozen.
    l.run(2.3);
    assert!(l.p.health < 21.0 && l.p.speed() < 7.0);
    l.run(4.0);
    assert!((40.0..70.0).contains(&l.p.health) && (7.0..9.5).contains(&l.p.speed()), "{} {}", l.p.health, l.p.speed());
    l.run(6.5);
    assert!(l.p.health == 100.0 && l.p.speed() > 10.4, "{} {}", l.p.health, l.p.speed());
}

#[test]
fn a_can_or_the_stim_heals_at_once() {
    for (worn, key) in [(Loadout { hip: HipGear::Can, ..Default::default() }, 0), (Loadout { back: BackGear::Overdrive, ..Default::default() }, 1)] {
        let mut l = Lab::full_speed(&[runway(300.0)]);
        l.p.loadout = worn;
        l.tick();
        l.p.strike(85.0);
        l.run(0.6);
        assert!(l.p.vigor() < 0.62, "{}", l.p.vigor());
        let on = |l: &mut Lab, on: bool| if key == 0 { l.input.hip = on } else { l.input.back = on };
        on(&mut l, true);
        l.tick();
        on(&mut l, false);
        l.run(0.7);
        assert!(l.p.health == 100.0 && l.p.vigor() > 0.97 && l.p.speed() > 10.4, "{} {} {}", l.p.health, l.p.vigor(), l.p.speed());
    }
}

// --- open air ---------------------------------------------------------------------------

#[test]
fn speed_fades_in_open_air_but_not_over_a_gap() {
    let after = |speed: f32, secs: f32, uncapped: bool| {
        let mut l = midair(&[], Vec3::new(0.0, 900.0, 0.0), Vec3::new(0.0, 6.0, -speed));
        free(&mut l, uncapped);
        l.input.wish = Vec2::Y;
        for _ in 0..(secs / SIM_DT) as usize {
            // Held at one height, or it would become a skydive, which has rules of its own.
            l.p.vel.y = 0.0;
            l.tick();
        }
        l.p.speed()
    };
    // Over a normal gap a dash stays crisp.
    assert!(after(20.0, 0.75, false) > 19.6, "{}", after(20.0, 0.75, false));
    // The longer in the air, the less is left above a run.
    let left: Vec<f32> = [1.0, 1.75, 2.5, 3.5, 5.0].iter().map(|t| after(20.0, *t, false)).collect();
    assert!(left.windows(2).all(|w| w[1] < w[0] - 0.4), "{left:?}");
    assert!((12.5..15.5).contains(&left[3]), "{left:?}");
    // Never below a run, and nothing for runners.
    assert!(after(20.0, 12.0, false) >= 10.69 && (after(10.0, 4.0, false) - 10.0).abs() < 0.05);
    // The uncapper takes no part in it.
    assert!((after(20.0, 3.5, true) - 20.0).abs() < 0.05);
}

// --- slides -----------------------------------------------------------------------------

/// Into a slide at `speed`, Down held; how long it lasts.
fn slide(worn: Loadout, speed: f32) -> (Lab, f32) {
    let mut l = Lab::full_speed(&[runway(400.0)]);
    l.p.loadout = worn;
    l.tick();
    l.p.vel = Vec3::new(0.0, 0.0, -speed);
    l.input.down = true;
    l.until(0.2, |p| p.state == MoveState::Slide);
    let t = l.until(12.0, |p| p.state != MoveState::Slide);
    (l, t)
}

#[test]
fn slides_last_as_long_as_the_legs_do() {
    let of = |glove: Glove, left: LeftGear| slide(Loadout { glove, left, ..Default::default() }, 30.0).1;
    let first = of(Glove::Runner, LeftGear::None);
    assert!((first - 1.5).abs() < 0.03, "{first}");
    let (bare, best) = (of(Glove::Bare, LeftGear::None), of(Glove::Radiant, LeftGear::None));
    assert!(bare < first - 0.1 && best > first + 0.8, "{bare} {first} {best}");
    for held in [LeftGear::MagRail, LeftGear::Clamp] {
        let long = of(Glove::Runner, held);
        assert!((long / first - 1.5).abs() < 0.04, "{held:?} {long}");
    }
}

#[test]
fn out_of_legs_a_slide_ends_on_the_feet_and_the_pace_goes() {
    let (mut l, _) = slide(Loadout { glove: Glove::Runner, ..Default::default() }, 26.0);
    assert!(l.p.state == MoveState::Run && l.p.slide_left() < 0.02, "{:?}", l.p.state);
    assert!(l.p.speed() > 18.0, "until here it was a slide: {}", l.p.speed());
    // Down still held does nothing: there is nothing left to slide on.
    l.run(0.5);
    assert!(l.p.state == MoveState::Run && l.p.speed() < 12.5, "legs brake: {:?} {}", l.p.state, l.p.speed());
    l.input.down = false;
    l.tick();
    l.p.vel = Vec3::new(0.0, 0.0, -20.0);
    // They come back, smoothly, while not sliding.
    let mut was = l.p.slide_left();
    for _ in 0..200 {
        l.tick();
        assert!((0.0..0.01).contains(&(l.p.slide_left() - was)), "{was} {}", l.p.slide_left());
        was = l.p.slide_left();
    }
    l.run(0.6);
    assert_eq!(l.p.slide_left(), 1.0);
    // Asked for too soon, it says so.
    let (mut l, _) = slide(Loadout { glove: Glove::Runner, ..Default::default() }, 26.0);
    l.input.down = false;
    l.run(0.05);
    l.log.clear();
    l.input.down = true;
    l.run(0.05);
    assert!(l.log.contains(&MoveEvent::Denied(Denied::Slide)) && l.p.state == MoveState::Run, "{:?}", l.log);
}

#[test]
fn a_grapple_in_a_slide_gives_the_legs_back() {
    let wall = slab([-20.0, 0.0, -64.0], [20.0, 40.0, -60.0]);
    let mut l = Lab::full_speed(&[runway(200.0), wall]);
    l.p.loadout = Loadout { glove: Glove::Runner, left: LeftGear::Grappler, ..Default::default() };
    l.p.pos = Vec3::new(0.0, 0.05, -34.0);
    l.p.vel = Vec3::new(0.0, 0.0, -20.0);
    l.input.down = true;
    l.run(0.75);
    assert!(l.p.state == MoveState::Slide && l.p.slide_left() < 0.55, "{:?} {}", l.p.state, l.p.slide_left());
    l.input.left = true;
    l.tick();
    l.input.left = false;
    assert!(l.p.hook.is_some() && l.p.slide_left() > 0.99, "{:?} {}", l.p.state, l.p.slide_left());
}

// --- vaults and jumps -------------------------------------------------------------------

#[test]
fn a_speed_vault_keeps_all_the_speed_and_makes_none() {
    for speed in [6.0, 10.7, 14.0, 20.0, 28.0] {
        for turn in [0.0, 0.5] {
            let rail = slab([-20.0, 0.0, -10.4], [20.0, 1.0, -10.0]);
            let mut l = Lab::new(&[runway(300.0), rail], Vec3::new(0.0, 0.05, -4.0));
            l.p.vault_mode = VaultMode::Speed;
            l.forward();
            l.p.vel = Vec3::new(0.0, 0.0, -speed);
            while !l.p.vault_ahead(&l.world, &l.tune) {
                l.p.vel = Vec3::new(0.0, 0.0, -speed);
                l.tick();
            }
            l.p.vel = Vec3::new(0.0, 0.0, -speed);
            l.input.jump = true;
            l.tick();
            l.input.jump = false;
            assert_eq!(l.p.state, MoveState::Vault, "{speed}");
            l.input.yaw = turn;
            let top = l.p.pos.y;
            let mut highest = top;
            l.until(1.5, |p| {
                highest = highest.max(p.pos.y);
                p.state != MoveState::Vault
            });
            let out = flat(l.p.vel);
            assert!((out - speed).abs() < 0.12, "{speed} in, {out} out");
            assert!(l.p.vel.y <= 0.0, "nothing up: {}", l.p.vel.y);
            // And round to the view.
            l.run(0.12);
            let heading = (-l.p.vel.x).atan2(-l.p.vel.z);
            if turn > 0.0 {
                assert!(heading > 0.35, "{speed}: turned {heading}");
            }
        }
    }
}

/// Run off the end of a roof at `speed`, jumping `short` metres before it.
fn off_roof(speed: f32, short: f32, uncapped: bool, mode: VaultMode) -> Lab {
    let roof = slab([-20.0, 20.0, -60.0], [20.0, 40.0, 30.0]);
    let mut l = Lab::new(&[roof], Vec3::new(0.0, 40.05, 0.0));
    free(&mut l, uncapped);
    l.p.vault_mode = mode;
    l.p.pos.z = -60.0 + short;
    l.p.vel = Vec3::new(0.0, 0.0, -speed);
    l.forward();
    l.log.clear();
    l.input.jump = true;
    l.tick();
    l.input.jump = false;
    l
}

#[test]
fn a_jump_right_at_the_edge_makes_more_of_the_speed() {
    for mode in VaultMode::ALL {
        for speed in [6.0, 8.0, 10.0] {
            let l = off_roof(speed, 0.4, false, mode);
            assert!(l.did(Trick::EdgeJump), "{mode:?} {speed} {:?} {:?} {}", l.tricks(), l.p.state, l.p.pos);
            assert!((1.22..=1.32).contains(&(l.p.speed() / speed)), "{mode:?}: {speed} became {}", l.p.speed());
        }
    }
    // Scales cleanly with existing dash momentum up to the V8 Legacy knee (~38 m/s),
    // then compresses smoothly with diminishing returns; Uncapper removes the knee entirely.
    let cap = Tuning::default().edge_cap;
    assert!(cap >= 36.0 && (off_roof(20.0, 0.4, false, VaultMode::Monkey).p.speed() - 20.0 * 1.75).abs() < 0.2);
    let fast_edge = off_roof(24.0, 0.4, false, VaultMode::Monkey).p.speed();
    assert!(fast_edge > cap && fast_edge < 44.0, "{fast_edge}");
    // The uncapper knows no such place.
    assert!((off_roof(30.0, 0.4, true, VaultMode::Monkey).p.speed() - 52.5).abs() < 0.5);
    // Two steps too early it is a jump like any other.
    let l = off_roof(10.0, 3.0, false, VaultMode::Monkey);
    assert!(!l.did(Trick::EdgeJump) && l.p.speed() < 10.8, "{:?} {}", l.tricks(), l.p.speed());
}

#[test]
fn a_jump_a_moment_after_the_edge_still_counts() {
    let mut l = off_roof(10.0, 14.0, false, VaultMode::Monkey);
    l.until(1.5, |p| p.grounded);
    l.until(2.0, |p| !p.grounded);
    l.run(0.05);
    l.tap_jump();
    assert!(l.did(Trick::EdgeJump) && l.p.speed() > 12.5, "{:?} {}", l.tricks(), l.p.speed());
}

/// Highest the feet get out of a jump on the flat at `speed`.
fn hop(speed: f32, sliding: bool, uncapped: bool) -> f32 {
    let mut l = Lab::full_speed(&[runway(600.0)]);
    free(&mut l, uncapped);
    l.p.vel = Vec3::new(0.0, 0.0, -speed);
    if sliding {
        l.input.down = true;
        l.until(0.2, |p| p.state == MoveState::Slide);
        l.p.vel = Vec3::new(0.0, 0.0, -speed);
    }
    l.input.jump = true;
    let mut top = 0.0f32;
    for _ in 0..(3.0 / SIM_DT) as usize {
        l.tick();
        l.input.jump = false;
        l.input.down = false;
        top = top.max(l.p.pos.y);
    }
    top
}

#[test]
fn speed_on_the_flat_jumps_higher_and_with_the_limit_off_a_lot() {
    let plain = hop(10.7, false, false);
    assert!((plain - 1.5).abs() < 0.15, "{plain}");
    let up: Vec<f32> = [16.0, 22.0, 30.0, 40.0].iter().map(|v| hop(*v, false, false)).collect();
    assert!(up[0] > plain + 0.4 && up.windows(2).all(|w| w[1] > w[0]), "{plain} {up:?}");
    assert!(up[3] < 4.2, "softly held back: {up:?}");
    let free: Vec<f32> = [22.0, 30.0, 40.0].iter().map(|v| hop(*v, false, true)).collect();
    assert!(free[1] > up[2] * 1.5 && free[2] > 7.0, "{free:?} against {up:?}");
    // Out of a slide the same.
    let (slow, fast, freed) = (hop(9.0, true, false), hop(24.0, true, false), hop(40.0, true, true));
    assert!(slow > plain && fast > slow + 0.8 && fast < 4.2 && freed > 7.0, "{slow} {fast} {freed}");
}

// --- the winch --------------------------------------------------------------------------

fn winch() -> Loadout {
    Loadout { left: LeftGear::Grappler, ..Default::default() }
}

#[test]
fn one_tap_is_all_the_winch_needs() {
    let wall = slab([-20.0, 0.0, -24.0], [20.0, 40.0, -20.0]);
    let mut l = midair(&[wall], Vec3::new(0.0, 20.0, -8.0), Vec3::new(0.0, 0.0, -4.0));
    l.p.loadout = winch();
    l.input.left = true;
    l.tick();
    // Let go at once: it goes on pulling, all the way.
    l.input.left = false;
    let from = l.p.pos.z;
    let t = l.until(1.4, |p| p.hook.is_none());
    assert!(t > 0.3 && from - l.p.pos.z > 7.0, "pulled {} m in {t} s", from - l.p.pos.z);
    // A second tap lets go early.
    let mut l = midair(&[wall], Vec3::new(0.0, 20.0, -8.0), Vec3::new(0.0, 0.0, -4.0));
    l.p.loadout = winch();
    for _ in 0..2 {
        l.input.left = true;
        l.tick();
        l.input.left = false;
        l.run(0.2);
    }
    assert!(l.p.hook.is_none() && l.p.pos.z > l.p.pos.z.min(-17.0));
}

#[test]
fn the_winch_reaches_forty_eight_studs_and_eighty_at_speed() {
    let reach = |speed: f32| {
        let l = midair(&[], Vec3::ZERO, Vec3::new(speed, 0.0, 0.0));
        let mut far = 0.0;
        for k in 30..300 {
            let d = k as f32 * 0.1;
            let world = shared::BoxWorld::new(&[slab([-400.0, 100.0, -d - 4.0], [400.0, 400.0, -d])]);
            let mut p = l.p.clone();
            p.pos = Vec3::new(0.0, 200.0, 0.0);
            p.vel = Vec3::new(speed, 0.0, 0.0);
            if p.aim_hook(&world, &Features::default(), &l.tune).is_some() {
                far = d;
            }
        }
        far
    };
    let far: Vec<f32> = [0.0, 5.0, 10.7, 16.0, 24.0, 40.0].iter().map(|v| reach(*v)).collect();
    assert!((far[0] - 14.5).abs() < 0.11, "{far:?}");
    assert!(far.windows(2).all(|w| w[1] >= w[0]) && (far[2] - 19.3).abs() < 0.2 && (23.0..25.0).contains(far.last().unwrap()), "{far:?}");
}

#[test]
fn the_winch_takes_the_edge_of_a_roof_just_above_the_aim() {
    let wall = slab([-20.0, 0.0, -24.0], [20.0, 10.0, -12.0]);
    let l = midair(&[wall], Vec3::new(0.0, 7.6, 0.0), Vec3::ZERO);
    let p = l.p.aim_hook(&l.world, &l.features, &l.tune).unwrap();
    assert!((p.y - 209.95).abs() < 0.02, "{p}");
}

/// Falling beside a long wall on the right at `fall` m/s; aim, tap, turn along the wall
/// after `wait` and hold on to it.
fn cancel(fall: f32, pitch: f32, turn_after: f32, catch: bool) -> Lab {
    let wall = slab([3.0, 0.0, -200.0], [8.0, 200.0, 100.0]);
    let floor = slab([-60.0, -2.0, -200.0], [60.0, 0.0, 100.0]);
    let mut l = Lab::new(&[wall, floor], Vec3::new(0.0, 0.05, 0.0));
    l.p.loadout = winch();
    l.p.teleport(Vec3::new(0.0, 34.0, 0.0), 0.0);
    l.p.vel = Vec3::new(0.0, -fall, -8.0);
    l.log.clear();
    // Forward and to the wall, up or down by `pitch`.
    let toward = -0.6;
    l.input = MoveInput { wish: Vec2::Y, yaw: toward, pitch, left: true, ..Default::default() };
    l.tick();
    l.input.left = false;
    assert!(l.p.hook.is_some(), "nothing hooked");
    let mut t = 0.0;
    while t < 3.0 && !l.log.contains(&MoveEvent::Died) {
        if t >= turn_after {
            (l.input.yaw, l.input.pitch) = (-0.1, 0.0);
            // One press, as a finger does it.
            l.input.jump = catch && t < turn_after + 0.08;
        }
        l.tick();
        t += SIM_DT;
        if l.p.state.is_wallrun() {
            break;
        }
    }
    l
}

#[test]
fn a_grapple_alone_never_saves_from_a_deadly_fall() {
    // Down and forward, and onto the wall as soon as it is there: that is the way out.
    let l = cancel(40.0, -0.35, 0.12, true);
    assert!(l.p.state.is_wallrun() && l.did(Trick::GrappleCancel) && l.p.vel.y > -3.0, "{:?} {:?}", l.p.state, l.tricks());
    // Aimed up or level, the fall goes on as it was, and no wall takes it.
    for pitch in [0.0, 0.5] {
        let l = cancel(40.0, pitch, 0.12, true);
        assert!(l.log.contains(&MoveEvent::Died) && !l.did(Trick::GrappleCancel), "{pitch}: {:?}", l.tricks());
    }
    // Hooked right and then nothing: the ground is as hard as ever.
    let l = cancel(40.0, -0.35, 0.5, false);
    assert!(l.log.contains(&MoveEvent::Died), "{:?} {:?}", l.p.state, l.tricks());
    // Too slow onto the wall.
    let l = cancel(40.0, -0.35, 0.6, true);
    assert!(l.log.contains(&MoveEvent::Died) && !l.did(Trick::GrappleCancel), "{:?}", l.tricks());
}

#[test]
fn a_harmless_fall_is_simply_ended_by_the_winch() {
    let wall = slab([-20.0, 0.0, -24.0], [20.0, 40.0, -20.0]);
    let mut l = midair(&[wall], Vec3::new(0.0, 20.0, -6.0), Vec3::new(0.0, -16.0, -4.0));
    l.p.loadout = winch();
    l.input = MoveInput { pitch: 0.25, left: true, ..Default::default() };
    l.run(0.35);
    assert!(l.p.vel.y > 0.0 && l.p.hook.is_some(), "{}", l.p.vel);
}

/// Not a test of right or wrong: how wide the way out is, for whoever tunes it.
#[test]
fn the_way_out_is_narrow_but_there() {
    let mut open = 0;
    let mut picture = String::new();
    for p in (-9..=3).rev() {
        let pitch = p as f32 * 0.1;
        picture += &format!("{:>4.0} deg ", pitch.to_degrees());
        for k in 0..14 {
            let l = cancel(40.0, pitch, k as f32 * 0.05, true);
            let ok = l.did(Trick::GrappleCancel);
            open += ok as usize;
            picture.push(if ok { '#' } else { '.' });
        }
        picture.push('\n');
    }
    println!("{picture}");
    assert!((8..80).contains(&open), "{open} of 182 ways work\n{picture}");
}
