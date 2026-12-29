//! V11b Milestone 1 tests: 1:1 *PARKOUR Reborn* Beta movement tech & physics.

use glam::{Vec2, Vec3};
use shared::loadout::RebornLoadout;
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

    // 2. Gumpy & God Gumpy via grappler chain (down -> up -> Gumpy)!
    let mut g = reborn_sim(Vec3::new(0.0, 4.0, 0.0), 0.0);
    g.grounded = false;
    g.vel = Vec3::new(0.0, 4.0, -12.0);
    // Simulate Boing/Wumpy setup then downward grapple -> upward grapple!
    let anchor_world = BoxWorld::new(&[
        Solid::from_min_max(Vec3::new(-40.0, -2.0, -40.0), Vec3::new(40.0, 0.0, 40.0), Surface::White, Role::Ground),
        Solid::from_min_max(Vec3::new(-6.0, 0.0, -18.0), Vec3::new(6.0, 22.0, -14.0), Surface::White, Role::Building),
    ]);
    // Trigger downward grapple then upward grapple via look pitch.
    g.step(&MoveInput { wish: Vec2::Y, left: true, pitch: -0.6, yaw: 0.0, ..Default::default() }, &anchor_world, &features, &tune, SIM_DT);
    // Wait out grapple cooldown while keeping runner airborne!
    for _ in 0..180 {
        g.grounded = false;
        g.vel = Vec3::new(0.0, 4.0, 0.0);
        g.pos = Vec3::new(0.0, 4.0, 0.0);
        g.step(&MoveInput { wish: Vec2::Y, left: false, yaw: 0.0, ..Default::default() }, &anchor_world, &features, &tune, SIM_DT);
    }
    g.grounded = false;
    g.vel = Vec3::new(0.0, 4.0, -14.0);
    g.step(&MoveInput { wish: Vec2::Y, left: true, pitch: 0.35, yaw: 0.0, ..Default::default() }, &anchor_world, &features, &tune, SIM_DT);
    g.grounded = false;
    g.vel = Vec3::new(0.0, 5.0, -15.0);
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
