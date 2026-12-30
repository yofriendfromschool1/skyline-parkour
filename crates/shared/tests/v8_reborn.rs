//! V8 Milestone 4: Reborn futuristic Glass City map, physics ruleset, Swing Bars,
//! Wallrun Billboards, indoor-outdoor flow atriums, and full bot verification of every
//! Reborn crossing and all 6 Reborn Time Trials.

use glam::Vec3;
use shared::bot::Bot;
use shared::city::{City, District};
use shared::loadout::{BackGear, LeftGear, Loadout};
use shared::movement::{MoveEvent, MoveInput, MoveState, PlayerSim, Tuning, yaw_of};
use shared::tricks::Trick;
use shared::world::{Billboard, BoxWorld, Features, Role, Solid, Surface, SwingBar};
use shared::{DEFAULT_SEED, GameMode, SIM_DT};

fn reborn_sim(pos: Vec3, yaw: f32) -> PlayerSim {
    let mut s = PlayerSim::new(pos, yaw);
    s.mode = GameMode::Reborn;
    s
}

#[test]
fn glass_city_generation_is_deterministic_futuristic_and_distinct_from_legacy() {
    let legacy = City::generate_mode(DEFAULT_SEED, GameMode::Legacy);
    let reborn_a = City::generate_mode(DEFAULT_SEED, GameMode::Reborn);
    let reborn_b = City::generate_mode(DEFAULT_SEED, GameMode::Reborn);

    assert_eq!(legacy.mode, GameMode::Legacy);
    assert_eq!(reborn_a.mode, GameMode::Reborn);
    // Strict determinism for identical seed.
    assert_eq!(reborn_a.buildings.len(), reborn_b.buildings.len());
    assert_eq!(reborn_a.solids.len(), reborn_b.solids.len());
    assert_eq!(reborn_a.trams.len(), reborn_b.trams.len());
    assert_eq!(reborn_a.features.bars.len(), reborn_b.features.bars.len());
    assert_eq!(reborn_a.features.billboards.len(), reborn_b.features.billboards.len());

    // Distinct futuristic Glass City map with all signature elements.
    assert_ne!(legacy.buildings.len(), reborn_a.buildings.len());
    assert!(reborn_a.buildings.len() >= 180, "expected full ~1.8 km Glass City, got {} buildings", reborn_a.buildings.len());
    assert!(reborn_a.trams.len() >= 8, "expected gliding elevated mag-trams, got {}", reborn_a.trams.len());
    assert!(reborn_a.features.bars.len() >= 8, "expected horizontal Swing Bars, got {}", reborn_a.features.bars.len());
    assert!(reborn_a.features.billboards.len() >= 3, "expected Wallrun Billboards, got {}", reborn_a.features.billboards.len());
    assert!(reborn_a.features.doors.len() >= 12, "expected glass atrium sliding/smashable doors, got {}", reborn_a.features.doors.len());
    assert!(reborn_a.trees.len() >= 20, "expected rooftop sky-garden trees, got {}", reborn_a.trees.len());
    assert!(reborn_a.courses.len() >= 15, "expected 15+ dedicated Reborn Time Trials (8 core + 7 tall towers), got {}", reborn_a.courses.len());
    assert!(reborn_a.links.len() >= 15, "expected verified Glass City crossings, got {}", reborn_a.links.len());

    // District names reflect redesigned V9 futuristic Reborn districts.
    assert_eq!(reborn_a.district_name(District::Starter), "Skyline Heights");
    assert_eq!(reborn_a.district_name(District::Downtown), "Glass Spire Core");
    assert_eq!(reborn_a.district_name(District::Midtown), "Billboard Canyon");
    assert_eq!(reborn_a.district_name(District::Industrial), "Omni Transit Hub");
    assert_eq!(reborn_a.district_name(District::Construction), "Helios Research");
    assert_eq!(reborn_a.district_name(District::Spire), "Helios Apex Spire");
    assert_eq!(legacy.district_name(District::Starter), "Starter Plaza");

    // Mag-trams glide smoothly over time without teleporting or NaN.
    for tram in &reborn_a.trams {
        let p0 = tram.pos_at(0.0);
        let p1 = tram.pos_at(1.0);
        assert!(p0.is_finite() && p1.is_finite());
        assert!(p0.distance(p1) > 1.0 && p0.distance(p1) < 65.0, "unexpected tram speed: {}", p0.distance(p1));
    }
}

#[test]
fn reborn_flow_and_shift_dash_burst_and_cooldown() {
    let world = BoxWorld::new(&[Solid::from_min_max(Vec3::new(-40.0, -2.0, -240.0), Vec3::new(40.0, 0.0, 40.0), Surface::White, Role::Ground)]);
    let features = Features::default();
    let tune = Tuning::default();
    let mut s = reborn_sim(Vec3::new(0.0, 0.05, 0.0), 0.0);

    // Run forward cleanly to build Reborn Flow smoothly.
    let mut early_speed = 0.0f32;
    let mut peak_speed = 0.0f32;
    for tick in 0..360 {
        let inp = MoveInput { wish: glam::Vec2::new(0.0, 1.0), ..Default::default() };
        s.step(&inp, &world, &features, &tune, SIM_DT);
        if tick == 45 {
            early_speed = s.speed();
        }
        peak_speed = peak_speed.max(s.speed());
    }
    assert!(s.reborn_flow() > 0.35, "running unbroken should build Reborn Flow, got {}", s.reborn_flow());
    assert!(peak_speed > early_speed + 0.8, "Flow should smoothly build top sprint speed: early={early_speed:.2}, peak={peak_speed:.2}");

    // Trigger directional Shift Dash burst via Charge key!
    let pre = s.speed();
    let mut saw_dash = false;
    for tick in 0..6 {
        let inp = MoveInput { wish: glam::Vec2::new(0.0, 1.0), charge: tick == 0, ..Default::default() };
        s.step(&inp, &world, &features, &tune, SIM_DT);
        if s.events.iter().any(|e| matches!(e, MoveEvent::Trick(Trick::ShiftDash))) {
            saw_dash = true;
        }
    }
    assert!(saw_dash, "Shift Dash should fire Trick::ShiftDash");
    assert!(s.speed() > pre + 3.0, "Shift Dash must burst forward speed: pre={pre:.2}, post={:.2}", s.speed());
    assert!(s.shift_dash_ready() < 0.25, "Shift Dash must go on cooldown right after firing");

    // Pressing charge again immediately during cooldown must NOT double-trigger.
    s.events.clear();
    let mut second = false;
    for _ in 0..10 {
        let inp = MoveInput { wish: glam::Vec2::new(0.0, 1.0), charge: true, ..Default::default() };
        s.step(&inp, &world, &features, &tune, SIM_DT);
        if s.events.iter().any(|e| matches!(e, MoveEvent::Trick(Trick::ShiftDash))) {
            second = true;
        }
    }
    assert!(!second, "Shift Dash cooldown must prevent immediate spam");
}

#[test]
fn reborn_swing_bar_clears_wide_canyon_cleanly() {
    // Two rooftops separated by a 16 m canyon, with a horizontal Swing Bar suspended across it!
    let world = BoxWorld::new(&[
        Solid::from_min_max(Vec3::new(-10.0, 0.0, 8.0), Vec3::new(10.0, 40.0, 30.0), Surface::White, Role::Building),
        Solid::from_min_max(Vec3::new(-10.0, 0.0, -30.0), Vec3::new(10.0, 40.0, -8.0), Surface::White, Role::Building),
    ]);
    let features = Features::default().with_bars(vec![SwingBar {
        pos: Vec3::new(0.0, 43.0, 3.0),
        axis: Vec3::X,
        half_len: 3.4,
        mounts: [Vec3::new(-3.58, 40.0, 8.8), Vec3::new(3.58, 40.0, 8.8)],
    }]);
    let tune = Tuning::default();
    let mut s = reborn_sim(Vec3::new(0.0, 40.05, 22.0), 0.0);

    let mut grabbed = false;
    let mut launched = false;
    let mut landed_across = false;
    for _ in 0..420 {
        let near_edge = s.grounded && s.pos.z < 9.5 && s.pos.z > 7.8;
        let ready_launch = s.state == MoveState::SwingBar && s.state_t > 0.14;
        let inp = MoveInput {
            wish: glam::Vec2::new(0.0, 1.0),
            jump: near_edge || ready_launch,
            ..Default::default()
        };
        s.step(&inp, &world, &features, &tune, SIM_DT);
        if s.state == MoveState::SwingBar {
            grabbed = true;
        }
        if s.events.iter().any(|e| matches!(e, MoveEvent::Trick(Trick::SwingLaunch))) {
            launched = true;
        }
        if s.grounded && s.pos.z < -8.0 && s.pos.y >= 39.8 {
            landed_across = true;
            break;
        }
    }
    assert!(grabbed, "runner must grab horizontal Swing Bar midair (pos={:?})", s.pos);
    assert!(launched, "runner must launch off Swing Bar with Space");
    assert!(landed_across, "Swing Bar launch must clear the 16 m canyon cleanly (final pos={:?})", s.pos);
}

#[test]
fn reborn_billboard_wallrun_and_slide_vault_and_roll() {
    // Wallrun Billboard on the right along a gap + low vault rail on the landing roof.
    let world = BoxWorld::new(&[
        Solid::from_min_max(Vec3::new(-8.0, 0.0, 6.0), Vec3::new(8.0, 20.0, 26.0), Surface::White, Role::Building),
        Solid::from_min_max(Vec3::new(-8.0, 0.0, -34.0), Vec3::new(8.0, 20.0, -6.0), Surface::White, Role::Building),
        // Billboard panel standing at x = +2.0 spanning z = -7..+7.
        Solid::from_min_max(Vec3::new(2.0, 20.4, -7.5), Vec3::new(2.4, 24.4, 7.5), Surface::RunnerOrange, Role::Route),
        // Waist-high vault rail across landing roof at z = -18.
        Solid::from_min_max(Vec3::new(-5.0, 20.0, -18.3), Vec3::new(5.0, 20.95, -17.7), Surface::RunnerRed, Role::Route),
    ]);
    let features = Features::default().with_billboards(vec![Billboard {
        pos: Vec3::new(2.0, 22.4, 0.0),
        normal: Vec3::NEG_X,
        half_width: 7.5,
        half_height: 2.0,
    }]);
    let tune = Tuning::default();
    let mut s = reborn_sim(Vec3::new(1.15, 20.05, 20.0), 0.0);

    let mut saw_billboard = false;
    for _ in 0..220 {
        let near_gap = s.grounded && s.pos.z < 7.8 && s.pos.z > 5.8;
        let in_gap = !s.grounded && s.pos.z < 6.0 && s.pos.z > -6.5;
        let inp = MoveInput {
            wish: glam::Vec2::new(if in_gap { 0.35 } else { 0.0 }, 1.0),
            jump: near_gap || in_gap,
            ..Default::default()
        };
        s.step(&inp, &world, &features, &tune, SIM_DT);
        if s.events.iter().any(|e| matches!(e, MoveEvent::Trick(Trick::BillboardRun))) {
            saw_billboard = true;
        }
    }
    assert!(saw_billboard, "wallrunning a Wallrun Billboard must trigger Trick::BillboardRun");

    // Slide Vault: sprint on landing roof, enter Momentum Slide before the waist-high rail, then tap Jump!
    let mut sv = reborn_sim(Vec3::new(0.0, 20.05, -7.0), 0.0);
    let mut saw_slide_vault = false;
    let mut jumped_rail = false;
    for _ in 0..240 {
        let in_slide_zone = sv.pos.z < -13.5 && sv.pos.z > -17.6;
        let press_jump = sv.state == MoveState::Slide && sv.pos.z < -16.1 && !jumped_rail;
        if press_jump {
            jumped_rail = true;
        }
        let inp = MoveInput {
            wish: glam::Vec2::new(0.0, 1.0),
            down: in_slide_zone,
            jump: press_jump,
            ..Default::default()
        };
        sv.step(&inp, &world, &features, &tune, SIM_DT);
        if sv.events.iter().any(|e| matches!(e, MoveEvent::Trick(Trick::SlideVault))) {
            saw_slide_vault = true;
            break;
        }
    }
    assert!(saw_slide_vault, "sliding into a low rail in Reborn mode must trigger Trick::SlideVault (state={:?}, pos={:?}, spd={:.2})", sv.state, sv.pos, sv.speed());

    // Reborn Paraglider carries smooth high horizontal speed with low sink rate.
    let mut g = reborn_sim(Vec3::new(0.0, 80.0, 0.0), 0.0);
    g.loadout = Loadout { left: LeftGear::Grappler, back: BackGear::Glider, ..Default::default() };
    g.vel = Vec3::new(0.0, -5.0, -14.0);
    let mut saw_paraglide = false;
    for tick in 0..90 {
        let inp = MoveInput { wish: glam::Vec2::new(0.0, 1.0), back: tick == 2, ..Default::default() };
        g.step(&inp, &world, &features, &tune, SIM_DT);
        if g.events.iter().any(|e| matches!(e, MoveEvent::Trick(Trick::Paraglide))) {
            saw_paraglide = true;
        }
    }
    assert!(saw_paraglide, "opening Glider in Reborn mode must fire Trick::Paraglide");
    assert!(g.speed() >= 12.5 && g.vel.y >= -2.2, "Reborn Paraglider should sustain high glide speed and gentle sink: spd={:.2}, vy={:.2}", g.speed(), g.vel.y);
}

#[test]
fn reborn_bot_completes_every_glass_city_crossing_and_all_six_reborn_trials() {
    let city = City::generate_mode(DEFAULT_SEED, GameMode::Reborn);
    let world = city.world();
    let tune = Tuning::default();

    // 1. Verify EVERY advertised crossing in Glass City (`city.links`).
    let mut link_failures = Vec::new();
    for (idx, link) in city.links.iter().enumerate() {
        let start = link.path[0].pos + Vec3::Y * 0.08;
        let yaw = yaw_of(link.path[1].pos - link.path[0].pos);
        let mut sim = reborn_sim(start, yaw);
        let mut bot = Bot::new(link.path.clone(), start);
        for _ in 0..6500 {
            if bot.done() {
                break;
            }
            let inp = bot.think(&sim, &world, SIM_DT);
            sim.step(&inp, &world, &city.features, &tune, SIM_DT);
        }
        if !bot.done() {
            link_failures.push(format!("link #{idx} ({:?} {}->{}) stuck at {:?}, target {:?}", link.kind, link.from, link.to, sim.pos, link.path.last().map(|w| w.pos)));
        }
    }
    assert!(link_failures.is_empty(), "Failed Glass City crossings ({}/{}):\n{}", link_failures.len(), city.links.len(), link_failures.join("\n"));

    // 2. Verify ALL 15 Reborn Time Trials (8 core + 7 multi-tier climbable tall towers) end-to-end!
    assert!(city.courses.len() >= 15, "expected 15+ Reborn courses, got {}", city.courses.len());
    for course in &city.courses {
        let start = course.path[0].pos + Vec3::Y * 0.08;
        let mut sim = reborn_sim(start, course.start_yaw);
        let mut bot = Bot::new(course.path.clone(), start);
        let mut next_gate = 0usize;
        for _ in 0..12000 {
            let inp = bot.think(&sim, &world, SIM_DT);
            sim.step(&inp, &world, &city.features, &tune, SIM_DT);
            if let Some(&g) = course.gates.get(next_gate)
                && sim.pos.distance(g) < 5.5
            {
                next_gate += 1;
            }
            if bot.done() && next_gate >= course.gates.len() {
                break;
            }
        }
        assert!(
            bot.done() && next_gate >= course.gates.len(),
            "Reborn trial '{}' failed: done={}, gates={}/{}, pos={:?}, hp={:.0}",
            course.name,
            bot.done(),
            next_gate,
            course.gates.len(),
            sim.pos,
            sim.health
        );
    }
}
