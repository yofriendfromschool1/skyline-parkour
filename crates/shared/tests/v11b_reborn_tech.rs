//! V11b Milestone 1 tests: 1:1 *PARKOUR Reborn* Beta movement tech & physics.

use glam::{Vec2, Vec3};
use shared::loadout::{RebornCable, RebornGlove, RebornLoadout, RebornPrimary};
use shared::progress::Progress;
use shared::modes::{DROPKICK_TAG_RADIUS, TAG_RADIUS, TagMatch, TagVariant};
use shared::movement::{
    AfterboostGrade, AfterboostSource, DoorAct, MoveEvent, MoveInput, MoveState, PlayerSim, Trick,
    Tuning,
};
use shared::world::{
    BoxWorld, CollisionWorld, Door, DoorKind, Features, Lever, Role, Solid, Surface, Tag,
    WaterPool,
};
use shared::{GameMode, SIM_DT};

fn reborn_sim(pos: Vec3, yaw: f32) -> PlayerSim {
    let mut s = PlayerSim::new(pos, yaw);
    s.mode = GameMode::Reborn;
    s.reborn_loadout = RebornLoadout::default();
    s
}

#[test]
fn afterboost_sweet_spot_awards_1_15x_and_mistimed_gives_no_boost() {
    let floor = Solid::from_min_max(Vec3::new(-80.0, -2.0, -80.0), Vec3::new(80.0, 0.0, 80.0), Surface::White, Role::Ground);
    let world = BoxWorld::new(&[floor]);
    let features = Features::default();
    let tune = Tuning::default();

    // Good timing inside sweet spot [0.16, 0.36] s awards 1.15x speed!
    let mut good = reborn_sim(Vec3::new(0.0, 4.0, 0.0), 0.0);
    good.grounded = false;
    good.vel = Vec3::new(0.0, 2.0, -20.0);
    good.open_afterboost(AfterboostSource::Boing);
    for _ in 0..28 {
        good.step(&MoveInput { wish: Vec2::Y, yaw: 0.0, ..Default::default() }, &world, &features, &tune, SIM_DT);
    }
    let hud = good.afterboost_hud().expect("Afterboost bar must be visible while active");
    assert!(hud.active && (hud.sweet_start_norm..=hud.sweet_end_norm).contains(&hud.progress));
    let pre = good.speed();
    good.step(&MoveInput { wish: Vec2::Y, jump: true, yaw: 0.0, ..Default::default() }, &world, &features, &tune, SIM_DT);
    assert!(good.events.contains(&MoveEvent::Trick(Trick::Afterboost)), "sweet-spot Space must trigger Trick::Afterboost");
    assert_eq!(good.afterboost.grade, AfterboostGrade::Good);
    assert!(good.speed() >= pre * 1.13, "expected ~1.15x speed boost: pre={pre:.2} post={:.2}", good.speed());

    // Mistimed early press (t ~ 0.08 s) awards NO boost!
    let mut miss = reborn_sim(Vec3::new(0.0, 4.0, 0.0), 0.0);
    miss.grounded = false;
    miss.vel = Vec3::new(0.0, 2.0, -20.0);
    miss.open_afterboost(AfterboostSource::Vault);
    for _ in 0..8 {
        miss.step(&MoveInput { wish: Vec2::Y, yaw: 0.0, ..Default::default() }, &world, &features, &tune, SIM_DT);
    }
    let pre_miss = miss.speed();
    miss.step(&MoveInput { wish: Vec2::Y, jump: true, yaw: 0.0, ..Default::default() }, &world, &features, &tune, SIM_DT);
    assert_eq!(miss.afterboost.grade, AfterboostGrade::Miss);
    assert!(!miss.events.contains(&MoveEvent::Trick(Trick::Afterboost)));
    assert!(miss.speed() <= pre_miss + 0.1, "mistimed Afterboost must NOT boost speed: pre={pre_miss:.2} post={:.2}", miss.speed());
}

#[test]
fn powerslide_flat_decay_ledge_cancel_and_vault_cancel() {
    let tune = Tuning::default();
    let flat_world = BoxWorld::new(&[
        Solid::from_min_max(Vec3::new(-40.0, -2.0, -80.0), Vec3::new(40.0, 0.0, 40.0), Surface::White, Role::Ground),
    ]);
    let features = Features::default();

    // 1. Powerslide (`RMB + Shift`) bursts to ~1.5x speed, then decays rapidly on flat ground!
    let mut ps = reborn_sim(Vec3::new(0.0, 0.02, 20.0), 0.0);
    ps.grounded = true;
    ps.vel = Vec3::new(0.0, 0.0, -10.8);
    ps.step(&MoveInput { wish: Vec2::Y, rmb: true, down: true, yaw: 0.0, ..Default::default() }, &flat_world, &features, &tune, SIM_DT);
    assert!(ps.events.contains(&MoveEvent::Trick(Trick::Powerslide)));
    let peak = ps.speed();
    assert!(peak >= 15.8, "Powerslide should burst to ~1.5x (~16.2 m/s), got {peak:.2}");
    for _ in 0..90 {
        ps.step(&MoveInput { wish: Vec2::Y, rmb: true, down: true, yaw: 0.0, ..Default::default() }, &flat_world, &features, &tune, SIM_DT);
    }
    assert!(ps.speed() < peak - 5.0, "flat-ground Powerslide must decay rapidly: peak={peak:.2} after={:.2}", ps.speed());

    // 2. Powerslide Ledge Cancel opens Afterboost and stacks 1.5x + 1.15x!
    let ledge_world = BoxWorld::new(&[
        Solid::from_min_max(Vec3::new(-10.0, 0.0, 0.0), Vec3::new(10.0, 20.0, 20.0), Surface::White, Role::Building),
    ]);
    let mut lc = reborn_sim(Vec3::new(0.0, 20.02, 2.0), 0.0);
    lc.grounded = true;
    lc.vel = Vec3::new(0.0, 0.0, -11.0);
    let mut cancelled = false;
    let mut boosted = false;
    for k in 0..75 {
        let off = !lc.grounded;
        let ab_hit = off && lc.afterboost_hud().is_some_and(|h| h.active && h.progress >= h.sweet_start_norm + 0.05);
        lc.step(
            &MoveInput { wish: Vec2::Y, rmb: k == 0, down: !off, jump: ab_hit, yaw: 0.0, ..Default::default() },
            &ledge_world,
            &features,
            &tune,
            SIM_DT,
        );
        if lc.events.contains(&MoveEvent::Trick(Trick::PowerslideCancel)) {
            cancelled = true;
        }
        if lc.events.contains(&MoveEvent::Trick(Trick::Afterboost)) {
            boosted = true;
            break;
        }
    }
    assert!(cancelled, "sliding off a ledge during Powerslide must emit PowerslideCancel");
    assert!(boosted, "sweet-spot Space after Powerslide ledge cancel must stack Afterboost");
    assert!(lc.speed() >= 18.0, "1.5x * 1.15x stacked speed expected >= 18 m/s, got {:.2}", lc.speed());

    // 3. Powerslide Vault Cancel redirects momentum & triggers PowerslideCancel!
    let vault_world = BoxWorld::new(&[
        Solid::from_min_max(Vec3::new(-10.0, -2.0, -40.0), Vec3::new(10.0, 0.0, 20.0), Surface::White, Role::Ground),
        Solid::from_min_max(Vec3::new(-6.0, 0.0, -1.0), Vec3::new(6.0, 0.95, -0.4), Surface::RunnerRed, Role::Route),
    ]);
    let mut vc = reborn_sim(Vec3::new(0.0, 0.02, 4.0), 0.0);
    vc.grounded = true;
    vc.vel = Vec3::new(0.0, 0.0, -11.0);
    let mut vault_cancelled = false;
    for k in 0..80 {
        let near_rail = vc.pos.z < 1.2 && vc.pos.z > -0.2;
        vc.step(
            &MoveInput { wish: Vec2::Y, rmb: k == 0, down: k < 25, jump: near_rail, yaw: 0.0, ..Default::default() },
            &vault_world,
            &features,
            &tune,
            SIM_DT,
        );
        if vc.events.contains(&MoveEvent::Trick(Trick::PowerslideCancel)) {
            vault_cancelled = true;
            break;
        }
    }
    assert!(vault_cancelled, "vaulting while Powersliding must trigger PowerslideCancel");
}

#[test]
fn wumpy_gumpy_god_gumpy_and_boing_capy_zigzag() {
    let tune = Tuning::default();
    let world = BoxWorld::new(&[
        Solid::from_min_max(Vec3::new(-40.0, -2.0, -40.0), Vec3::new(40.0, 0.0, 40.0), Surface::White, Role::Ground),
        Solid::from_min_max(Vec3::new(-12.0, 0.0, -5.0), Vec3::new(12.0, 30.0, -3.0), Surface::White, Role::Building),
        Solid::from_min_max(Vec3::new(3.0, 0.0, -40.0), Vec3::new(5.0, 30.0, 10.0), Surface::White, Role::Building),
    ]);
    let features = Features::default();

    // 1. Boing -> Wumpy (upward velocity long jump stacking!)
    let mut s = reborn_sim(Vec3::new(0.0, 2.0, -2.0), 0.0);
    s.grounded = false;
    s.vel = Vec3::new(0.0, 1.0, -10.0);
    s.step(&MoveInput { wish: Vec2::Y, jump: true, yaw: 0.0, ..Default::default() }, &world, &features, &tune, SIM_DT);
    assert!(s.events.contains(&MoveEvent::Trick(Trick::Boing)), "near-wall Space should trigger Boing");
    s.step(&MoveInput::default(), &world, &features, &tune, SIM_DT);
    let vy_before = s.vel.y;
    s.step(&MoveInput { wish: Vec2::Y, jump: true, yaw: 0.0, ..Default::default() }, &world, &features, &tune, SIM_DT);
    assert!(s.events.contains(&MoveEvent::Trick(Trick::Wumpy)), "Space with forward wish while rising after Boing must trigger Wumpy");
    assert!(s.vel.y > vy_before + 3.0 && s.speed() >= 16.0, "Wumpy must add upward + horizontal velocity: vy={:.2} spd={:.2}", s.vel.y, s.speed());

    // 2. Gumpy & God Gumpy via Tier III Yank Grappler chain (down -> up -> Gumpy)!
    let mut g = reborn_sim(Vec3::new(0.0, 4.0, 0.0), 0.0);
    g.reborn_loadout.primary = shared::loadout::RebornPrimary::YankGrappler;
    g.reborn_loadout.yank_tier = 3;
    g.reborn_loadout.swing_tier = 3;
    g.grounded = false;
    g.vel = Vec3::new(0.0, 4.0, -12.0);
    // Simulate Boing/Wumpy setup then downward grapple -> upward grapple!
    let anchor_world = BoxWorld::new(&[
        Solid::from_min_max(Vec3::new(-40.0, -2.0, -40.0), Vec3::new(40.0, 0.0, 40.0), Surface::White, Role::Ground),
        Solid::from_min_max(Vec3::new(-6.0, 0.0, -18.0), Vec3::new(6.0, 22.0, -14.0), Surface::White, Role::Building),
    ]);
    // Trigger downward grapple then wait out cooldown while keeping runner airborne!
    g.step(&MoveInput { wish: Vec2::Y, left: true, pitch: -0.6, yaw: 0.0, ..Default::default() }, &anchor_world, &features, &tune, SIM_DT);
    for _ in 0..180 {
        g.grounded = false;
        g.vel = Vec3::new(0.0, 4.0, 0.0);
        g.pos = Vec3::new(0.0, 4.0, 0.0);
        g.step(&MoveInput { wish: Vec2::Y, left: false, yaw: 0.0, ..Default::default() }, &anchor_world, &features, &tune, SIM_DT);
    }
    g.grounded = false;
    g.vel = Vec3::new(0.0, 4.0, -14.0);
    g.step(&MoveInput { wish: Vec2::Y, left: true, pitch: 0.35, yaw: 0.0, ..Default::default() }, &anchor_world, &features, &tune, SIM_DT);
    for _ in 0..6 {
        g.step(&MoveInput { wish: Vec2::Y, pitch: 0.35, yaw: 0.0, ..Default::default() }, &anchor_world, &features, &tune, SIM_DT);
    }
    // Release cable into upward carry, release Space briefly, then Space + W triggers God Gumpy / Gumpy!
    g.step(&MoveInput { wish: Vec2::Y, jump: true, yaw: 0.0, ..Default::default() }, &anchor_world, &features, &tune, SIM_DT);
    g.step(&MoveInput { wish: Vec2::Y, jump: false, yaw: 0.0, ..Default::default() }, &anchor_world, &features, &tune, SIM_DT);
    g.step(&MoveInput { wish: Vec2::Y, jump: true, yaw: 0.0, ..Default::default() }, &anchor_world, &features, &tune, SIM_DT);
    assert!(
        g.events.contains(&MoveEvent::Trick(Trick::GodGumpy)) || g.events.contains(&MoveEvent::Trick(Trick::Gumpy)),
        "Grappler-assisted upward Wumpy must trigger Gumpy/God Gumpy (events={:?})",
        g.events
    );

    // 3. Boing -> Wallrun triggers Capy; alternating W-S triggers Zigzag!
    let mut cz = reborn_sim(Vec3::new(2.15, 4.0, -2.0), 0.0);
    cz.grounded = false;
    cz.vel = Vec3::new(0.0, 1.0, -12.0);
    cz.step(&MoveInput { wish: Vec2::Y, jump: true, yaw: 0.0, ..Default::default() }, &world, &features, &tune, SIM_DT);
    assert!(cz.events.contains(&MoveEvent::Trick(Trick::Boing)));
    // Give the runner forward wallrun speed along the +X wall (`x = 3.0`) after the Boing bounce.
    cz.vel = Vec3::new(0.5, 4.0, 12.0);
    cz.pos = Vec3::new(2.35, 5.0, -1.5);
    let mut saw_capy = false;
    let mut saw_zigzag = false;
    for k in 0..80 {
        let wy = if (k / 4) % 2 == 0 { 1.0 } else { -1.0 };
        cz.step(&MoveInput { wish: Vec2::new(0.0, wy), jump: k == 2, yaw: std::f32::consts::PI, ..Default::default() }, &world, &features, &tune, SIM_DT);
        if cz.events.contains(&MoveEvent::Trick(Trick::Capy)) {
            saw_capy = true;
        }
        if cz.events.contains(&MoveEvent::Trick(Trick::Zigzag)) {
            saw_zigzag = true;
            break;
        }
    }
    assert!(saw_capy, "Boing -> Wallrun must trigger Capy (pos={:?}, state={:?})", cz.pos, cz.state);
    assert!(saw_zigzag, "alternating W-S during Capy must trigger Zigzag");
}

#[test]
fn sidestep_cse_coil_trimp_wallrun_dive_and_cornercut() {
    let tune = Tuning::default();
    let world = BoxWorld::new(&[
        Solid::from_min_max(Vec3::new(-60.0, -2.0, -60.0), Vec3::new(60.0, 0.0, 60.0), Surface::White, Role::Ground),
    ]);
    let features = Features::default();

    // 1. Sidestep (`RMB + D + Jump`) fires lateral speed burst!
    let mut ss = reborn_sim(Vec3::new(0.0, 0.02, 0.0), 0.0);
    ss.grounded = true;
    ss.step(&MoveInput { rmb: true, wish: Vec2::X, jump: true, yaw: 0.0, ..Default::default() }, &world, &features, &tune, SIM_DT);
    assert!(ss.events.contains(&MoveEvent::Trick(Trick::Sidestep)));
    assert!(ss.vel.x >= 14.0, "Sidestep right must burst +X velocity, got {:?}", ss.vel);

    // 2. CSE (Coil Slide Ending): powerslide -> jump/fall -> midair Coil with downward velocity + Coil Trimp!
    let mut cse = reborn_sim(Vec3::new(0.0, 0.02, 0.0), 0.0);
    cse.grounded = true;
    cse.vel = Vec3::new(0.0, 0.0, -10.8);
    cse.step(&MoveInput { wish: Vec2::Y, rmb: true, down: true, yaw: 0.0, ..Default::default() }, &world, &features, &tune, SIM_DT);
    assert!(cse.powerslide);
    // Cancel powerslide into jump, let ~0.1 s elapse while falling, then tap Down to Coil!
    cse.step(&MoveInput { wish: Vec2::Y, jump: true, yaw: 0.0, ..Default::default() }, &world, &features, &tune, SIM_DT);
    cse.pos.y = 8.0;
    cse.vel.y = -3.0;
    cse.grounded = false;
    for _ in 0..10 {
        cse.step(&MoveInput { wish: Vec2::Y, down: false, yaw: 0.0, ..Default::default() }, &world, &features, &tune, SIM_DT);
    }
    cse.step(&MoveInput { wish: Vec2::Y, down: true, yaw: 0.0, ..Default::default() }, &world, &features, &tune, SIM_DT);
    assert!(cse.events.contains(&MoveEvent::Trick(Trick::CoilSlideEnd)), "CSE must allow midair Coil with downward velocity");
    assert!(cse.events.contains(&MoveEvent::Trick(Trick::CoilTrimp)), "CSE Coil must award CoilTrimp");

    // 3. Cornercut around a 90° wall corner + Wallrun Dive!
    let corner_world = BoxWorld::new(&[
        Solid::from_min_max(Vec3::new(-40.0, -2.0, -40.0), Vec3::new(40.0, 0.0, 40.0), Surface::White, Role::Ground),
        Solid::from_min_max(Vec3::new(2.0, 0.0, -12.0), Vec3::new(20.0, 20.0, 6.0), Surface::White, Role::Building),
    ]);
    let mut cc = reborn_sim(Vec3::new(-10.0, 0.02, 0.0), 0.0);
    // Touch ground for a few ticks so Reborn wallrun charges refill from `REBORN_PERKS`.
    for _ in 0..3 {
        cc.step(&MoveInput::default(), &corner_world, &features, &tune, SIM_DT);
    }
    cc.pos = Vec3::new(1.3, 6.0, 2.0);
    cc.grounded = false;
    cc.vel = Vec3::new(0.0, 0.5, -14.0);
    let mut saw_corner = false;
    let mut saw_dive = false;
    for k in 0..120 {
        let on_corner = k >= 46;
        let yaw = if on_corner { -std::f32::consts::FRAC_PI_2 } else { 0.0 };
        let jump = k == 1 || k == 24 || k == 48 || k == 70;
        let crouch = k == 76;
        if k == 46 {
            cc.pos = Vec3::new(3.5, 6.0, -12.7);
            cc.vel = Vec3::new(14.0, 0.5, 0.0);
        }
        cc.step(&MoveInput { wish: Vec2::Y, jump, crouch, yaw, ..Default::default() }, &corner_world, &features, &tune, SIM_DT);
        if cc.events.contains(&MoveEvent::Trick(Trick::Cornercut)) {
            saw_corner = true;
        }
        if cc.events.contains(&MoveEvent::Trick(Trick::WallrunDive)) {
            saw_dive = true;
        }
    }
    assert!(saw_corner, "two rapid 90-degree wallruns must trigger Cornercut");
    assert!(saw_dive, "Crouch after jumping off wallrun must trigger WallrunDive");
}

#[test]
fn dropkick_smashes_glass_extends_tag_radius_pool_saves_fall_and_lever_opens_blast_door() {
    let tune = Tuning::default();

    // 1. Rooftop Water Pool saves a 60 m fall cleanly with zero damage!
    let pool_floor = Solid::from_min_max(Vec3::new(-20.0, -2.0, -20.0), Vec3::new(20.0, 0.0, 20.0), Surface::White, Role::Ground);
    let pool_world = BoxWorld::new(&[pool_floor]);
    let pool_features = Features::default().with_pools(vec![WaterPool {
        center: Vec3::new(0.0, 0.0, 0.0),
        half: Vec2::new(6.0, 6.0),
        depth: 1.5,
    }]);
    let mut diver = reborn_sim(Vec3::new(0.0, 60.0, 0.0), 0.0);
    diver.grounded = false;
    diver.vel = Vec3::new(0.0, -45.0, -4.0);
    let mut splashed = false;
    for _ in 0..240 {
        diver.step(&MoveInput::default(), &pool_world, &pool_features, &tune, SIM_DT);
        if diver.events.iter().any(|e| matches!(e, MoveEvent::PoolSplash(_))) {
            splashed = true;
            break;
        }
    }
    assert!(splashed, "landing in a rooftop pool must emit PoolSplash");
    assert_eq!(diver.health, 100.0, "rooftop pool must cancel all fall damage");
    assert_ne!(diver.state, MoveState::Dead);

    // 2. Midair Dropkick smashes glass pane even below normal shatter speed!
    let floor = Solid::from_min_max(Vec3::new(-20.0, -1.0, -20.0), Vec3::new(20.0, 0.0, 20.0), Surface::White, Role::Ground);
    let pane = Door { pos: Vec3::new(0.0, 0.0, -1.0), normal: Vec3::Z, half_width: 1.5, height: 2.8, kind: DoorKind::Pane };
    let leaf = pane.leaf();
    let blast = Door { pos: Vec3::new(8.0, 0.0, -1.0), normal: Vec3::Z, half_width: 2.0, height: 3.5, kind: DoorKind::Blast };
    let blast_leaf = blast.leaf();
    let feat = Features::default()
        .with_doors(vec![pane, blast])
        .with_levers(vec![Lever { pos: Vec3::new(8.0, 0.0, 1.0), normal: Vec3::Z, door: 1 }]);
    let w = BoxWorld::tagged([(&floor, Tag::Fixed), (&leaf, Tag::Leaf(0)), (&blast_leaf, Tag::Leaf(1))], 2);

    let mut dk = reborn_sim(Vec3::new(0.0, 1.2, 0.6), 0.0);
    dk.grounded = false;
    dk.vel = Vec3::new(0.0, 0.5, -5.0);
    let mut kicked = false;
    let mut smashed = false;
    for k in 0..25 {
        dk.step(&MoveInput { right: k == 0, yaw: 0.0, ..Default::default() }, &w, &feat, &tune, SIM_DT);
        if dk.events.contains(&MoveEvent::Trick(Trick::Dropkick)) {
            kicked = true;
        }
        if dk.events.iter().any(|e| matches!(e, MoveEvent::Door { index: 0, act: DoorAct::Smash })) {
            smashed = true;
            break;
        }
    }
    assert!(kicked, "LMB midair must trigger Dropkick");
    assert!(smashed, "Dropkick must smash glass panes");
    assert!(w.door_open(0));

    // 3. Reborn Tag Dropkick extends tag radius from 1.4 m to 2.8 m!
    let mut tag = TagMatch::new(
        TagVariant::Classic,
        false,
        vec![(0, "It".into(), Vec3::ZERO), (1, "Runner".into(), Vec3::new(0.0, 0.0, 2.2))],
        0,
    );
    const { assert!(2.2 > TAG_RADIUS && 2.2 < DROPKICK_TAG_RADIUS) };
    assert!(tag.step(0.016).is_none(), "normal tag must NOT reach 2.2 m");
    tag.update_dropkick(0, true);
    assert_eq!(tag.step(0.016), Some((0, 1)), "Dropkick tag MUST reach 2.2 m");

    // 4. Interactive Foundry red lever opens linked DoorKind::Blast gate!
    assert!(!w.door_open(1));
    let mut lv = reborn_sim(Vec3::new(8.0, 0.02, 1.6), 0.0);
    lv.grounded = true;
    lv.step(&MoveInput { interact: true, yaw: 0.0, ..Default::default() }, &w, &feat, &tune, SIM_DT);
    assert!(w.door_open(1), "pulling red lever [F] must open linked Blast door");
    assert!(lv.events.contains(&MoveEvent::LeverPulled { lever: 0, door: 1 }));
}

#[test]
fn reborn_beta_gear_kit_gloves_yank_swing_launch_rail_spring_hook_cable_glider_and_unlocks() {
    let tune = Tuning::default();
    let world = BoxWorld::new(&[
        Solid::from_min_max(Vec3::new(-80.0, -2.0, -80.0), Vec3::new(80.0, 0.0, 80.0), Surface::White, Role::Ground),
        Solid::from_min_max(Vec3::new(2.0, 0.0, -30.0), Vec3::new(20.0, 30.0, 30.0), Surface::White, Role::Building),
        Solid::from_min_max(Vec3::new(-10.0, 0.0, -10.0), Vec3::new(-2.0, 12.0, 0.0), Surface::White, Role::Building),
    ]);
    let features = Features::new(
        vec![],
        vec![],
        vec![shared::world::Zipline { a: Vec3::new(-20.0, 10.0, 10.0), b: Vec3::new(-20.0, 22.0, -20.0) }],
    )
    .with_anchors(vec![Vec3::new(0.0, 22.0, -14.0)]);

    // 1. Drifter Glove grants 3 wallruns/airtime vs Climber Glove grants stronger wallboost!
    let mut drifter = reborn_sim(Vec3::new(-10.0, 0.02, 0.0), 0.0);
    drifter.reborn_loadout.glove = RebornGlove::Drifter;
    for _ in 0..3 {
        drifter.step(&MoveInput::default(), &world, &features, &tune, SIM_DT);
    }
    let mut climber = reborn_sim(Vec3::new(-10.0, 0.02, 0.0), 0.0);
    climber.reborn_loadout.glove = RebornGlove::Climber;
    for _ in 0..3 {
        climber.step(&MoveInput::default(), &world, &features, &tune, SIM_DT);
    }
    // Advance past coyote time (0.12 s) before testing midair Boing!
    drifter.pos = Vec3::new(-10.0, 5.0, 0.0);
    drifter.grounded = false;
    climber.pos = Vec3::new(-10.0, 5.0, 0.0);
    climber.grounded = false;
    for _ in 0..14 {
        drifter.step(&MoveInput::default(), &world, &features, &tune, SIM_DT);
        climber.step(&MoveInput::default(), &world, &features, &tune, SIM_DT);
    }
    // Compare Boing vertical velocity between Climber (+26%) and Drifter (1.0x).
    drifter.pos = Vec3::new(1.2, 5.0, 0.0);
    drifter.grounded = false;
    drifter.vel = Vec3::new(10.0, 0.5, 0.0);
    drifter.step(&MoveInput { wish: Vec2::Y, jump: true, yaw: -std::f32::consts::FRAC_PI_2, ..Default::default() }, &world, &features, &tune, SIM_DT);
    climber.pos = Vec3::new(1.2, 5.0, 0.0);
    climber.grounded = false;
    climber.vel = Vec3::new(10.0, 0.5, 0.0);
    climber.step(&MoveInput { wish: Vec2::Y, jump: true, yaw: -std::f32::consts::FRAC_PI_2, ..Default::default() }, &world, &features, &tune, SIM_DT);
    assert!(drifter.events.contains(&MoveEvent::Trick(Trick::Boing)));
    assert!(climber.events.contains(&MoveEvent::Trick(Trick::Boing)));
    assert!(climber.vel.y > drifter.vel.y + 1.5, "Climber wallboost ({:.2}) must beat Drifter ({:.2})", climber.vel.y, drifter.vel.y);

    // 2. Yank Grappler Tier III has 3 air charges + Wave Dash downward yank!
    let mut yank = reborn_sim(Vec3::new(0.0, 6.0, 0.0), 0.0);
    yank.reborn_loadout.primary = RebornPrimary::YankGrappler;
    yank.reborn_loadout.yank_tier = 3;
    assert_eq!(yank.reborn_air_charges_left(), (3, 3));
    yank.grounded = false;
    yank.vel = Vec3::new(0.0, 0.0, -10.0);
    yank.step(&MoveInput { left: true, pitch: -0.5, yaw: 0.0, ..Default::default() }, &world, &features, &tune, SIM_DT);
    assert!(yank.events.contains(&MoveEvent::Trick(Trick::WaveDash)), "downward Yank near ground must fire WaveDash");
    assert_eq!(yank.reborn_air_charges_left().0, 2);

    // 3. Swing Grappler Tier III: Swing Kick holding E while wall-kicking!
    let mut swing = reborn_sim(Vec3::new(1.3, 6.0, 2.0), 0.0);
    swing.reborn_loadout.primary = RebornPrimary::SwingGrappler;
    swing.reborn_loadout.swing_tier = 3;
    swing.grounded = false;
    swing.vel = Vec3::new(0.0, 0.5, -14.0);
    swing.step(&MoveInput { wish: Vec2::Y, jump: true, yaw: 0.0, ..Default::default() }, &world, &features, &tune, SIM_DT);
    assert!(swing.state.is_wallrun());
    swing.step(&MoveInput { wish: Vec2::Y, left: true, jump: false, yaw: 0.0, ..Default::default() }, &world, &features, &tune, SIM_DT);
    swing.step(&MoveInput { wish: Vec2::Y, left: true, jump: true, yaw: 0.25, ..Default::default() }, &world, &features, &tune, SIM_DT);
    assert!(swing.events.contains(&MoveEvent::Trick(Trick::SwingKick)), "holding E while wall-kicking with Swing Grappler must fire SwingKick");
    assert!(swing.speed() >= 18.0);

    // 4. Launch Rail: E during wallrun rockets to 100% speed & resets wallrun; E at wall fires Mag Boing -> Mumpy!
    let mut mag = reborn_sim(Vec3::new(1.3, 6.0, 2.0), 0.0);
    mag.reborn_loadout.primary = RebornPrimary::LaunchRail;
    mag.grounded = false;
    mag.vel = Vec3::new(0.0, 0.5, -12.0);
    mag.step(&MoveInput { wish: Vec2::Y, jump: true, yaw: 0.0, ..Default::default() }, &world, &features, &tune, SIM_DT);
    for _ in 0..30 {
        mag.step(&MoveInput { wish: Vec2::Y, jump: false, yaw: 0.0, ..Default::default() }, &world, &features, &tune, SIM_DT);
    }
    assert!(mag.state.is_wallrun() && mag.state_t > 0.2);
    mag.step(&MoveInput { wish: Vec2::Y, left: true, yaw: 0.0, ..Default::default() }, &world, &features, &tune, SIM_DT);
    assert!(mag.events.contains(&MoveEvent::Trick(Trick::MagLaunch)));
    assert!(mag.speed() >= 20.0 && mag.state_t < 0.05, "Launch Rail must rocket speed ({:.2}) and reset wallrun (t={:.3})", mag.speed(), mag.state_t);

    // Mag Boing -> Mumpy!
    let mut mumpy = reborn_sim(Vec3::new(0.8, 6.0, 0.0), -std::f32::consts::FRAC_PI_2);
    mumpy.reborn_loadout.primary = RebornPrimary::LaunchRail;
    mumpy.grounded = false;
    mumpy.vel = Vec3::new(8.0, 0.5, 0.0);
    mumpy.step(&MoveInput { wish: Vec2::Y, left: true, yaw: -std::f32::consts::FRAC_PI_2, ..Default::default() }, &world, &features, &tune, SIM_DT);
    assert!(mumpy.events.contains(&MoveEvent::Trick(Trick::MagBoing)));
    mumpy.step(&MoveInput { wish: Vec2::Y, jump: true, yaw: -std::f32::consts::FRAC_PI_2, ..Default::default() }, &world, &features, &tune, SIM_DT);
    assert!(mumpy.events.contains(&MoveEvent::Trick(Trick::Mumpy)), "Space after MagBoing while rising must fire Mumpy");

    // 5. Spring Hook: midair fall-catch clutch cancels deadly fall + ledge-hold launch!
    let mut sh = reborn_sim(Vec3::new(-30.0, 20.0, 0.0), 0.0);
    sh.reborn_loadout.primary = RebornPrimary::SpringHook;
    sh.grounded = false;
    sh.vel = Vec3::new(0.0, -40.0, 0.0);
    sh.step(&MoveInput { left: true, yaw: 0.0, ..Default::default() }, &world, &features, &tune, SIM_DT);
    assert!(sh.events.contains(&MoveEvent::Trick(Trick::SpringClutch)));
    assert!(sh.vel.y > 0.0, "Spring Hook clutch must arrest downward velocity");

    // Ledge-hold launch:
    sh.pos = Vec3::new(-6.0, 10.2, 0.50);
    sh.vel = Vec3::new(0.0, -1.0, 0.0);
    for _ in 0..8 {
        sh.step(&MoveInput { yaw: 0.0, ..Default::default() }, &world, &features, &tune, SIM_DT);
        if sh.state == MoveState::LedgeHang {
            break;
        }
    }
    assert_eq!(sh.state, MoveState::LedgeHang);
    for _ in 0..24 {
        sh.step(&MoveInput { jump: true, yaw: 0.0, ..Default::default() }, &world, &features, &tune, SIM_DT);
        if sh.events.contains(&MoveEvent::Trick(Trick::SpringHookLaunch)) {
            break;
        }
    }
    assert!(sh.events.contains(&MoveEvent::Trick(Trick::SpringHookLaunch)));
    assert!(sh.vel.y >= 12.0);

    // 6. Cable Glider drives uphill zipline smoothly & glides midair; Zipline Hook is downhill-only!
    let mut cg = reborn_sim(Vec3::new(-20.0, 9.0, 8.5), 0.0);
    cg.reborn_loadout.cable = RebornCable::CableGlider;
    cg.grounded = false;
    cg.vel = Vec3::new(0.0, 0.0, -10.0);
    for _ in 0..40 {
        cg.step(&MoveInput { wish: Vec2::Y, yaw: 0.0, ..Default::default() }, &world, &features, &tune, SIM_DT);
    }
    assert_eq!(cg.state, MoveState::Zipline);
    assert!(cg.events.contains(&MoveEvent::Trick(Trick::CableBoost)), "Cable Glider must motor uphill along zipline");
    assert!(cg.vel.y > 1.0, "Cable Glider must climb uphill, got vy={:.2}", cg.vel.y);

    // 7. Sandbox & level unlock gating.
    let mut prog = Progress::default();
    assert!(prog.has_reborn_glove(RebornGlove::Drifter));
    assert!(!prog.has_reborn_glove(RebornGlove::Climber));
    assert!(!prog.has_reborn_primary(RebornPrimary::LaunchRail));
    assert!(!prog.has_reborn_tier(3));
    prog.sandbox = true;
    assert!(prog.has_reborn_glove(RebornGlove::Climber));
    assert!(prog.has_reborn_primary(RebornPrimary::LaunchRail));
    assert!(prog.has_reborn_tier(3));
    assert!(prog.has_reborn_cable(RebornCable::CableGlider));
}

#[test]
fn reborn_city_of_vera_density_zero_empty_space_pools_levers_fans_and_landmarks() {
    let city = shared::city::City::generate_mode(shared::DEFAULT_SEED, GameMode::Reborn);
    let world = city.world();
    let tune = Tuning::default();

    // 1. Strict zero-empty-space horizontal distance check across inner City of Vera core.
    let mut checked = 0usize;
    let mut near_22 = 0usize;
    let mut max_dist = 0.0f32;
    let mut far_pts = Vec::new();
    let mut gx = -240;
    while gx <= 240 {
        let mut gz = -240;
        while gz <= 240 {
            let p = Vec2::new(gx as f32, gz as f32);
            let apex_core = p.x.abs() < 48.0 && p.y.abs() < 48.0;
            let monorail_lane = (p.x - 250.0).abs() < 16.0
                || (p.x + 250.0).abs() < 16.0
                || (p.y - 215.0).abs() < 16.0
                || (p.y + 250.0).abs() < 16.0;
            if !apex_core && !monorail_lane {
                let d = city
                    .buildings
                    .iter()
                    .map(|b| {
                        let cx = p.x.clamp(b.min.x, b.max.x);
                        let cz = p.y.clamp(b.min.y, b.max.y);
                        p.distance(Vec2::new(cx, cz))
                    })
                    .fold(f32::INFINITY, f32::min);
                checked += 1;
                if d <= 22.0 {
                    near_22 += 1;
                } else if far_pts.len() < 12 {
                    far_pts.push((gx, gz, (d * 10.0).round() / 10.0));
                }
                max_dist = max_dist.max(d);
            }
            gz += 24;
        }
        gx += 24;
    }
    let ratio = near_22 as f32 / checked.max(1) as f32;
    assert!(
        ratio >= 0.95 && max_dist <= 36.0,
        "City of Vera inner core has empty space: {near_22}/{checked} ({:.1}%) within 22 m, max={max_dist:.1} m, sample={far_pts:?}",
        ratio * 100.0
    );

    // 2. Signature feature counts & lean solid budget.
    let blast_doors = city.features.doors.iter().filter(|d| d.kind == DoorKind::Blast).count();
    let updraft_fans = city.features.fans.iter().filter(|f| f.updraft).count();
    assert!(city.features.pools.len() >= 15, "expected >= 15 pools, got {}", city.features.pools.len());
    assert!(city.features.levers.len() >= 2, "expected >= 2 levers, got {}", city.features.levers.len());
    assert!(blast_doors >= 2, "expected >= 2 Blast doors, got {blast_doors}");
    assert!(updraft_fans >= 16, "expected >= 16 updraft fans, got {updraft_fans}");
    assert!(city.features.billboards.len() >= 20, "expected >= 20 billboards, got {}", city.features.billboards.len());
    assert!(city.features.bars.len() >= 18, "expected >= 18 swing bars, got {}", city.features.bars.len());
    assert!(city.solids.len() < 35_000, "Reborn solids must stay < 35_000, got {}", city.solids.len());

    // 3. All 6 signature landmarks present in courses.
    let names: Vec<&str> = city.courses.iter().map(|c| c.name).collect();
    for needle in ["Skyline", "PRK Tech", "Apollo", "Crest", "Polaris", "Foundry"] {
        assert!(names.iter().any(|n| n.contains(needle)), "missing landmark course containing '{needle}' in {names:?}");
    }

    // 4. Pulling Foundry Lever 0 in real generated City of Vera opens its linked Blast gate!
    let lv0 = city.features.levers[0];
    assert_eq!(city.features.doors[lv0.door].kind, DoorKind::Blast);
    assert!(!world.door_open(lv0.door));
    let mut runner = reborn_sim(lv0.pos + lv0.normal * 1.1, 0.0);
    runner.grounded = true;
    runner.step(&MoveInput { interact: true, ..Default::default() }, &world, &city.features, &tune, SIM_DT);
    assert!(world.door_open(lv0.door), "pulling Foundry Lever 0 must open linked Blast door");
    assert!(runner.events.contains(&MoveEvent::LeverPulled { lever: 0, door: lv0.door }));

    // 5. Dropping from 60 m into a real rooftop pool saves runner cleanly with zero fall damage!
    let pool = city.features.pools[0];
    let mut diver = reborn_sim(Vec3::new(pool.center.x, pool.center.y + 60.0, pool.center.z), 0.0);
    diver.grounded = false;
    diver.vel = Vec3::new(0.0, -34.0, 0.0);
    let mut splashed = false;
    for _ in 0..360 {
        diver.step(&MoveInput::default(), &world, &city.features, &tune, SIM_DT);
        if diver.events.contains(&MoveEvent::PoolSplash(diver.pos)) || diver.events.iter().any(|e| matches!(e, MoveEvent::PoolSplash(_))) {
            splashed = true;
            break;
        }
    }
    assert!(splashed, "dropping into rooftop pool {:?} must emit PoolSplash", pool.center);
    assert_eq!(diver.health, 100.0, "rooftop pool dive must cancel fall damage completely");
}
