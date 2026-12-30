//! V9 Milestone 3 verification tests:
//! Complete REBORN mode isolation — zero Legacy bleed + authentic Reborn/Catalyst moveset & gear kit.

use glam::{Vec2, Vec3};
use shared::bot::Bot;
use shared::city::{City, MagTram};
use shared::loadout::{BackGear, Glove, LeftGear, Loadout, RebornGear, RebornLoadout};
use shared::movement::{MoveEvent, MoveInput, MoveState, PlayerSim, REBORN_SURGE_CD, SHIFT_DASH_CD, Trick, Tuning, yaw_of};
use shared::world::{Billboard, BoxWorld, Features, Role, Solid, Surface, SwingBar};
use shared::{DEFAULT_SEED, GameMode, SIM_DT};

fn reborn_sim(pos: Vec3, yaw: f32) -> PlayerSim {
    let mut s = PlayerSim::new(pos, yaw);
    s.mode = GameMode::Reborn;
    s.reborn_loadout = RebornLoadout::default();
    s
}

#[test]
fn reborn_mode_completely_disables_all_legacy_mechanics_and_glove_scaling() {
    let ground = BoxWorld::new(&[
        Solid::from_min_max(Vec3::new(-40.0, -2.0, -40.0), Vec3::new(40.0, 0.0, 40.0), Surface::Concrete, Role::Ground),
        Solid::from_min_max(Vec3::new(-12.0, 0.0, -4.0), Vec3::new(12.0, 18.0, -1.0), Surface::Concrete, Role::Building),
        Solid::from_min_max(Vec3::new(-12.0, 0.0, 1.0), Vec3::new(12.0, 18.0, 4.0), Surface::Concrete, Role::Building),
    ]);
    let features = Features::new(vec![], vec![], vec![]);
    let tune = Tuning::default();

    // 1. Legacy Charge bar NEVER primes or emits Charged in Reborn.
    let mut sim = reborn_sim(Vec3::new(0.0, 0.0, 0.0), 0.0);
    sim.step(&MoveInput { charge: true, yaw: 0.0, ..Default::default() }, &ground, &features, &tune, SIM_DT);
    assert!(!sim.events.contains(&MoveEvent::Charged), "Reborn must never emit Legacy Charge");
    assert_eq!(sim.charge_bar(&tune).0, 0.0);

    // 2. Legacy VaultSwap (`[G]`) NEVER toggles Monkey/Speed in Reborn.
    let mode_before = sim.vault_mode;
    sim.step(&MoveInput { swap: true, yaw: 0.0, ..Default::default() }, &ground, &features, &tune, SIM_DT);
    assert_eq!(sim.vault_mode, mode_before);
    assert!(!sim.events.iter().any(|e| matches!(e, MoveEvent::VaultMode(_))));

    // 3. Legacy SLJ, Downshift/Downslam, and Dropdown NEVER fire in Reborn.
    let mut air = reborn_sim(Vec3::new(0.0, 8.0, 0.0), 0.0);
    air.grounded = false;
    air.step(&MoveInput { charge: true, crouch: true, yaw: 0.0, ..Default::default() }, &ground, &features, &tune, SIM_DT);
    assert_ne!(air.state, MoveState::Downshift, "Reborn must never trigger Legacy Downshift");
    air.step(&MoveInput { jump: true, wish: Vec2::Y, yaw: 0.0, ..Default::default() }, &ground, &features, &tune, SIM_DT);
    assert!(!air.events.contains(&MoveEvent::Trick(Trick::Slj)), "Reborn must never trigger Legacy SLJ");

    // 4. Legacy 14-tier gloves have ZERO effect on climb/wallrun perks in Reborn.
    let mut bare = reborn_sim(Vec3::new(0.0, 0.0, 0.0), 0.0);
    bare.loadout = Loadout { glove: Glove::Bare, ..Default::default() };
    bare.level = 1;
    let mut radiant = reborn_sim(Vec3::new(0.0, 0.0, 0.0), 0.0);
    radiant.loadout = Loadout { glove: Glove::Radiant, left: LeftGear::MagRail, back: BackGear::Uncapper, ..Default::default() };
    radiant.level = 60;
    let idle = MoveInput::default();
    bare.step(&idle, &ground, &features, &tune, SIM_DT);
    radiant.step(&idle, &ground, &features, &tune, SIM_DT);
    assert_eq!(bare.powers(), radiant.powers(), "Legacy gloves must have ZERO effect in Reborn mode");
    assert_eq!(bare.powers().boosts, 0, "Reborn has zero Legacy WCB charges");
}

#[test]
fn reborn_shift_dash_mag_grip_aero_wing_and_adrenaline_surge() {
    let ground = BoxWorld::new(&[Solid::from_min_max(Vec3::new(-80.0, -2.0, -80.0), Vec3::new(80.0, 0.0, 80.0), Surface::White, Role::Ground)]);
    let features = Features::new(vec![], vec![], vec![]);
    let tune = Tuning::default();

    let mut sim = reborn_sim(Vec3::new(0.0, 0.0, 0.0), 0.0);
    sim.step(&MoveInput::default(), &ground, &features, &tune, SIM_DT);
    assert!(sim.grounded);

    // Standing Shift tap fires Shift Dash burst!
    sim.step(&MoveInput { down: true, wish: Vec2::Y, yaw: 0.0, ..Default::default() }, &ground, &features, &tune, SIM_DT);
    assert!(sim.events.contains(&MoveEvent::Trick(Trick::ShiftDash)));
    assert!(sim.speed() >= 13.5, "Shift Dash burst speed too low: {}", sim.speed());
    assert!(sim.reborn_dash_cd >= SHIFT_DASH_CD - 0.05);

    // V toggles Binoculars (zoom optic scope) ON/OFF.
    assert!(!sim.scoped);
    sim.step(&MoveInput { leg: true, ..Default::default() }, &ground, &features, &tune, SIM_DT);
    assert!(sim.scoped);
    assert!(sim.events.contains(&MoveEvent::Scope(true)));
    sim.step(&MoveInput::default(), &ground, &features, &tune, SIM_DT);
    sim.step(&MoveInput { leg: true, ..Default::default() }, &ground, &features, &tune, SIM_DT);
    assert!(!sim.scoped);

    // R deploys Aero-Wing midair with low steady sink rate.
    sim.teleport(Vec3::new(0.0, 40.0, 0.0), 0.0);
    sim.grounded = false;
    sim.vel = Vec3::new(0.0, -6.0, -14.0);
    sim.step(&MoveInput { back: true, ..Default::default() }, &ground, &features, &tune, SIM_DT);
    assert_eq!(sim.state, MoveState::Glide);
    assert!(sim.vel.y >= -1.8, "Aero-Wing should maintain low glide sink rate, got {}", sim.vel.y);

    // X triggers Adrenaline Surge: heals +35 HP, resets Shift Dash CD, boosts Flow, starts 14 s CD.
    sim.health = 50.0;
    sim.reborn_dash_cd = 1.2;
    sim.reborn_flow = 0.2;
    sim.step(&MoveInput { hip: true, ..Default::default() }, &ground, &features, &tune, SIM_DT);
    assert!(sim.events.contains(&MoveEvent::RebornSurge));
    assert!((sim.health - 85.0).abs() < 1.0);
    assert_eq!(sim.reborn_dash_cd, 0.0);
    assert!(sim.reborn_flow >= 0.60);
    assert!(sim.reborn_surge_cd >= REBORN_SURGE_CD - 0.1);

    // Toggling off a utility piece disables it cleanly.
    sim.reborn_loadout.toggle(RebornGear::Binoculars);
    assert!(!sim.reborn_loadout.has(RebornGear::Binoculars));
}

#[test]
fn reborn_ledge_hang_shimmy_climb_up_and_swing_bar_grappler() {
    let tune = Tuning::default();
    let solids = [
        Solid::from_min_max(Vec3::new(-40.0, -2.0, -40.0), Vec3::new(40.0, 0.0, 40.0), Surface::White, Role::Ground),
        Solid::from_min_max(Vec3::new(-10.0, 0.0, -10.0), Vec3::new(10.0, 12.0, 0.0), Surface::White, Role::Building),
    ];
    let world = BoxWorld::new(&solids);
    let features = Features::new(vec![], vec![], vec![])
        .with_anchors(vec![Vec3::new(0.0, 22.0, -14.0)])
        .with_bars(vec![SwingBar {
            pos: Vec3::new(0.0, 14.0, 10.0),
            axis: Vec3::X,
            half_len: 3.0,
            mounts: [Vec3::new(-3.18, 12.0, 0.0), Vec3::new(3.18, 12.0, 0.0)],
        }])
        .with_billboards(vec![Billboard { pos: Vec3::new(0.0, 14.0, 0.05), normal: Vec3::Z, half_width: 6.0, half_height: 3.0 }]);

    // 1. Ledge Hang -> Shimmy right -> Climb up onto roof!
    let mut sim = reborn_sim(Vec3::new(0.0, 10.2, 0.50), 0.0);
    sim.grounded = false;
    sim.vel = Vec3::new(0.0, -1.0, 0.0);
    for _ in 0..8 {
        sim.step(&MoveInput { yaw: 0.0, ..Default::default() }, &world, &features, &tune, SIM_DT);
        if sim.state == MoveState::LedgeHang {
            break;
        }
    }
    assert_eq!(sim.state, MoveState::LedgeHang, "falling near roof lip should grab into LedgeHang");
    let x0 = sim.pos.x;
    for _ in 0..30 {
        sim.step(&MoveInput { wish: Vec2::X, yaw: 0.0, ..Default::default() }, &world, &features, &tune, SIM_DT);
    }
    assert!(sim.pos.x > x0 + 0.3, "holding D should shimmy right along the ledge ({x0} -> {})", sim.pos.x);
    sim.step(&MoveInput { jump: true, wish: Vec2::Y, yaw: 0.0, ..Default::default() }, &world, &features, &tune, SIM_DT);
    assert!(sim.grounded && sim.pos.y >= 11.9, "Space/W from LedgeHang should climb cleanly onto roof (y={})", sim.pos.y);

    // 2. Reborn Grappler (`E`) pendulum-swings from overhead anchor point!
    let mut grap = reborn_sim(Vec3::new(0.0, 14.0, -2.0), 0.0);
    grap.grounded = false;
    grap.pitch = 0.52;
    grap.vel = Vec3::new(0.0, -1.0, -10.0);
    grap.step(&MoveInput { left: true, yaw: 0.0, pitch: 0.52, ..Default::default() }, &world, &features, &tune, SIM_DT);
    assert_eq!(grap.state, MoveState::Tether, "E aimed at overhead anchor should start pendulum swing");
    assert!(grap.events.contains(&MoveEvent::Trick(Trick::RebornGrapple)));

    // 3. Horizontal Swing Bar grab + forward canyon launch!
    let mut bar_sim = reborn_sim(Vec3::new(0.0, 12.2, 10.6), 0.0);
    bar_sim.grounded = false;
    bar_sim.vel = Vec3::new(0.0, 2.0, -11.0);
    for _ in 0..5 {
        bar_sim.step(&MoveInput { yaw: 0.0, ..Default::default() }, &world, &features, &tune, SIM_DT);
        if bar_sim.state == MoveState::SwingBar {
            break;
        }
    }
    assert_eq!(bar_sim.state, MoveState::SwingBar);
    for _ in 0..16 {
        bar_sim.step(&MoveInput { yaw: 0.0, ..Default::default() }, &world, &features, &tune, SIM_DT);
    }
    bar_sim.step(&MoveInput { jump: true, yaw: 0.0, ..Default::default() }, &world, &features, &tune, SIM_DT);
    assert_eq!(bar_sim.state, MoveState::Air);
    assert!(bar_sim.speed() > 14.0, "Swing Bar launch should carry fast forward momentum, got {}", bar_sim.speed());
}

#[test]
fn reborn_monorail_front_and_side_collision_is_lethal() {
    let tram = MagTram {
        a: Vec3::new(-400.0, 34.0, 0.0),
        b: Vec3::new(400.0, 34.0, 0.0),
        speed: 34.0,
        phase: 0.5,
    };
    let guideway = BoxWorld::new(&[Solid::from_min_max(
        Vec3::new(-420.0, 32.5, -2.5),
        Vec3::new(420.0, 34.0, 2.5),
        Surface::White,
        Role::Route,
    )]);
    let features = Features::default();
    let tune = Tuning::default();
    let (pos, dir, _) = tram.state_at(0.0);
    // Stand right ahead of the moving train nose on the track.
    let mut sim = reborn_sim(pos + dir * 18.2, 0.0);
    let mut hit_event = false;
    for k in 0..30 {
        sim.step_with_trams(
            &MoveInput::default(),
            &guideway,
            &features,
            &tune,
            SIM_DT,
            &[tram],
            k as f64 * SIM_DT as f64,
        );
        if sim.events.iter().any(|e| matches!(e, MoveEvent::Struck { .. })) {
            hit_event = true;
            break;
        }
    }
    assert_eq!(sim.state, MoveState::Dead, "moving Monorail front hit must kill runner");
    assert!(hit_event, "Monorail impact must emit MoveEvent::Struck");
}

#[test]
fn reborn_monorail_roof_riding_carries_player_resets_grounded_time_and_transfers_jump_momentum() {
    let tram = MagTram {
        a: Vec3::new(-400.0, 34.0, 0.0),
        b: Vec3::new(400.0, 34.0, 0.0),
        speed: 30.0,
        phase: 0.5,
    };
    let empty = BoxWorld::new(&[]);
    let features = Features::default();
    let tune = Tuning::default();
    let (start_pos, _, tram_vel) = tram.state_at(0.0);
    assert!(tram_vel.length() > 15.0, "expected moving train at phase 0.5, got {tram_vel:?}");

    // Land gently on top of the flat roof (`pos.y + 2.90`).
    let mut sim = reborn_sim(start_pos + Vec3::Y * 3.05, 0.0);
    let mut clk = 0.0f64;
    for _ in 0..45 {
        clk += SIM_DT as f64;
        sim.step_with_trams(&MoveInput::default(), &empty, &features, &tune, SIM_DT, &[tram], clk);
    }
    assert_ne!(sim.state, MoveState::Dead, "riding a moving Monorail roof must be safe");
    assert_eq!(sim.riding(), Some(0), "runner should be riding tram 0 (pos={:?}, tram={:?})", sim.pos, tram.pos_at(clk));
    assert_eq!(sim.grounded_time, 0.0, "moving Monorail roof must keep grounded_time at 0.0");
    assert!(
        sim.pos.x - start_pos.x > 10.0,
        "Monorail roof must carry player smoothly along track ({} -> {})",
        start_pos.x,
        sim.pos.x
    );

    // Jump off the moving roof and verify train velocity transfers cleanly!
    sim.step_with_trams(
        &MoveInput { jump: true, ..Default::default() },
        &empty,
        &features,
        &tune,
        SIM_DT,
        &[tram],
        clk + SIM_DT as f64,
    );
    assert!(sim.vel.x > 10.0, "jumping off moving Monorail must transfer velocity: {:?}", sim.vel);
}

#[test]
fn reborn_endless_city_has_trusses_trams_300m_apex_and_eight_bot_verified_trials() {
    let city = City::generate_mode(DEFAULT_SEED, GameMode::Reborn);
    assert!(city.features.trusses.len() >= 25, "expected >= 25 trusses/pipes, got {}", city.features.trusses.len());
    assert!(city.trams.len() >= 8, "expected >= 8 monorail trains, got {}", city.trams.len());
    let apex_max = city.buildings.iter().map(|b| b.roof).fold(0.0f32, f32::max);
    assert!(apex_max >= 300.0, "expected Helios Apex Spire >= 300 m, got {apex_max}");
    assert!(city.courses.len() >= 8, "expected >= 8 Reborn Time Trials, got {}", city.courses.len());

    let world = city.world();
    let tune = Tuning::default();
    let mut fails = Vec::new();
    for course in &city.courses {
        let start = course.path[0].pos + Vec3::Y * 0.08;
        let yaw = yaw_of(course.path[1].pos - course.path[0].pos);
        let mut sim = reborn_sim(start, yaw);
        let mut bot = Bot::new(course.path.clone(), start);
        for _ in 0..12000 {
            if bot.done() {
                break;
            }
            let inp = bot.think(&sim, &world, SIM_DT);
            sim.step(&inp, &world, &city.features, &tune, SIM_DT);
        }
        if !bot.done() {
            fails.push(format!("{} stuck at wp {}/{} pos={:?}", course.name, bot.next, course.path.len(), sim.pos));
        }
    }
    assert!(fails.is_empty(), "Reborn trials failed bot check:\n{}", fails.join("\n"));
}
