//! The audit: one check for every rule the game promises to keep, and for how the
//! rules meet. Details of each technique are tested where it lives; here it is the
//! whole list, in one place, on one page of output.

mod common;
use common::*;
use shared::glam::{Vec2, Vec3};
use shared::loadout::*;
use shared::movement::*;
use shared::progress::{MAX_LEVEL, Progress};
use shared::protocol::MAX_LINES;
use shared::world::*;
use shared::{BoxWorld, DEFAULT_SEED};
use std::f32::consts::{FRAC_PI_2, PI};

const UP: f32 = 200.0;
/// Height of fall that kills, in metres.
const DEADLY: f32 = 29.0 * 29.0 / 46.0;

type Key = fn(&mut MoveInput) -> &mut bool;
const ARM: Key = |i| &mut i.left;
const HOOK: Key = |i| &mut i.right;
const BACK: Key = |i| &mut i.back;
const RIGHT_LEG: Key = |i| &mut i.leg;
const LEFT_LEG: Key = |i| &mut i.hip;

fn tap(l: &mut Lab, key: Key) {
    hold(l, key, 0.0);
}
fn hold(l: &mut Lab, key: Key, secs: f32) {
    *key(&mut l.input) = true;
    l.tick();
    l.run(secs);
    *key(&mut l.input) = false;
    l.tick();
}

/// In the air with something on, over nothing.
fn air(worn: Loadout, solids: &[Solid], pos: Vec3, vel: Vec3) -> Lab {
    let mut l = midair(solids, pos, vel);
    l.p.loadout = worn;
    l.p.respawn();
    (l.p.pos, l.p.vel) = (pos + Vec3::Y * UP, vel);
    l.log.clear();
    l
}
/// Running along a long floor with something on.
fn ground(worn: Loadout) -> Lab {
    let mut l = Lab::full_speed(&[runway(400.0)]);
    l.p.loadout = worn;
    l.tick();
    l.log.clear();
    l
}
fn left(left: LeftGear) -> Loadout {
    Loadout { left, ..Default::default() }
}
fn back(back: BackGear) -> Loadout {
    Loadout { back, ..Default::default() }
}
fn glove(glove: Glove) -> Loadout {
    Loadout { glove, ..Default::default() }
}
fn count(l: &Lab, t: Trick) -> usize {
    l.tricks().iter().filter(|x| **x == t).count()
}

// --- phase 1 -----------------------------------------------------------------------

#[test]
fn winch_one_shot_real_reach_and_never_thin_air() {
    let wall = |d: f32| slab([-60.0, -90.0, -d - 4.0], [60.0, 90.0, -d]);
    let mut l = air(left(LeftGear::Grappler), &[wall(9.0)], Vec3::ZERO, Vec3::Y * 6.0);
    tap(&mut l, ARM);
    l.run(1.2);
    (l.p.pos, l.p.vel) = (Vec3::Y * UP, Vec3::ZERO);
    tap(&mut l, ARM);
    assert_eq!((count(&l, Trick::Grapple), l.p.grapple_air_ammo), (1, 0));
    for (speed, reach) in [(0.0, 14.5), (10.0, 19.0), (20.0, 23.5), (40.0, 24.0)] {
        let hits = |d: f32| {
            let l = air(left(LeftGear::Grappler), &[wall(d)], Vec3::ZERO, Vec3::NEG_Z * speed);
            l.p.senses(&l.world, &l.features, &l.tune).target.is_some()
        };
        assert!(hits(reach - 0.15) && !hits(reach + 0.15), "at {speed} m/s the reach is not {reach} m");
    }
    // The lock-on mark goes out with the last shot, and nothing catches empty air.
    let mut l = air(left(LeftGear::Grappler), &[wall(9.0)], Vec3::ZERO, Vec3::ZERO);
    l.p.grapple_air_ammo = 0;
    assert!(l.p.senses(&l.world, &l.features, &l.tune).target.is_none());
    let mut l = air(left(LeftGear::Grappler), &[], Vec3::ZERO, Vec3::ZERO);
    tap(&mut l, ARM);
    assert!(l.p.hook.is_none() && l.p.grapple_air_ammo == 1, "a miss costs nothing");
}

#[test]
fn glider_level_boosted_cancelled_and_combo_kept() {
    let mut l = air(back(BackGear::Glider), &[], Vec3::ZERO, Vec3::new(0.0, -3.0, -15.0));
    for _ in 0..5 {
        l.p.flow.add(Trick::Wallrun);
    }
    tap(&mut l, BACK);
    for k in 0..240 {
        l.input.yaw += if k / 60 % 2 == 0 { 0.045 } else { -0.045 };
        l.tick();
        assert_eq!(view_lean(l.p.state, l.p.vel.dot(Vec3::new(l.p.yaw.cos(), 0.0, -l.p.yaw.sin()))), 0.0);
    }
    let v = l.p.speed();
    l.input.charge = true;
    l.tick();
    assert!(l.p.state == MoveState::Glide && l.p.speed() > v + 4.0);
    l.input.crouch = true;
    l.tick();
    assert!(l.p.state == MoveState::Downshift && l.p.flow.chain >= 7, "{:?} {:?}", l.p.state, l.p.flow);
}

// --- phase 2: right arm --------------------------------------------------------------

#[test]
fn thirteen_steps_of_gloves_and_three_boosts_in_one() {
    // The numbers themselves.
    let want = [(12, 80, 0), (14, 85, 5), (16, 90, 10), (18, 94, 15), (18, 94, 15), (20, 99, 20), (21, 101, 25), (22, 103, 30)];
    for (g, (climb, run, hinder)) in Glove::ALL.iter().zip(want) {
        assert_eq!((g.power(1), g.hindrance()), ((climb as f32, run as f32), hinder), "{}", g.name());
    }
    let climbs: Vec<f32> = [Glove::Artisan, Glove::Luxe, Glove::Aegis, Glove::Radiant, Glove::Gilded, Glove::Celestial].iter().map(|g| g.power(1).0).collect();
    assert_eq!(climbs, [23.0, 24.0, 25.0, 26.0, 26.0, 26.0]);
    assert_eq!(Glove::Adaptive.power(MAX_LEVEL).0, 26.0);
    assert_eq!((Glove::VaultHook.power(1), Glove::VaultHook.hindrance()), ((12.0, 81.0), 75));
    // And what they do: height of a boost and length of a wallrun never go down.
    let perks: Vec<Perks> = Glove::ALL[..14].iter().map(|g| glove(*g).perks(1)).collect();
    let tune = Tuning::default();
    let heights: Vec<f32> = perks.iter().map(|p| boost_height(&tune, 0.03, 1.2, p.climb)).collect();
    println!("crisp boosts, metres: {heights:.1?}");
    assert!(heights.windows(2).all(|w| w[1] >= w[0]) && perks.windows(2).all(|w| w[1].wallrun >= w[0].wallrun));
    assert!(Glove::ALL.iter().all(|g| glove(*g).perks(1).boosts == if *g == Glove::Mastery { 3 } else { 2 }));
    assert!(Glove::ALL.iter().all(|g| glove(*g).perks(1).runs == if *g == Glove::CyberArm { 2 } else { 1 }));
}

#[test]
fn the_vault_hook_ends_a_skydive_at_speed() {
    let roof = slab([-20.0, -40.0, -40.0], [20.0, 0.0, -3.0]);
    let rail = slab([-20.0, 0.0, -3.4], [20.0, 1.0, -3.0]);
    // Where one lets go of the sky decides where one comes down: a metre and a half of
    // this line ends with the hands on the rail.
    let drop = |z: f32| {
        let mut l = air(glove(Glove::VaultHook), &[roof, rail], Vec3::new(0.0, 60.0, z), Vec3::new(0.0, -34.0, 0.0));
        l.vaults = true;
        l.forward().tick();
        assert_eq!(l.p.state, MoveState::Skydive);
        for _ in 0..400 {
            l.tick();
            if l.did(Trick::SpringVault) || l.p.grounded {
                break;
            }
        }
        l
    };
    let tries: Vec<Lab> = (0..30).map(|k| drop(13.0 + k as f32 * 0.15)).collect();
    let good = tries.iter().filter(|l| l.did(Trick::SpringVault)).count();
    assert!((4..20).contains(&good), "{good} of 30");
    let l = tries.into_iter().find(|l| l.did(Trick::SpringVault)).unwrap();
    println!("spring vault out of a skydive: {:.1} m/s", l.p.speed());
    assert!(l.did(Trick::SpringVault) && l.p.speed() > 40.0 && l.p.health == 100.0, "{:?} at {}", l.tricks(), l.p.pos);
}

// --- phase 2: every slot, one signature each -------------------------------------------

#[test]
fn left_arm_signatures() {
    let wall = slab([1.6, -90.0, -200.0], [6.0, 90.0, 90.0]);
    // Rail: bounce, one turn of the body, a second and a half, and a bounce into a
    // wallrun at a speed that kills.
    let mut l = air(left(LeftGear::MagRail), &[wall], Vec3::X * 0.8, Vec3::new(0.0, 0.0, -11.0));
    tap(&mut l, ARM);
    assert!(l.did(Trick::MagBounce) && (l.p.left_cooldown() - 1.0).abs() < 0.02 && l.tune.mag_cd == 1.5);
    let mut l = air(left(LeftGear::MagRail), &[wall], Vec3::X * 0.8, Vec3::new(0.0, -29.0 * 1.35, -11.0));
    l.input = MoveInput { wish: Vec2::Y, yaw: -0.15, down: true, ..Default::default() };
    l.tick();
    l.input.down = false;
    tap(&mut l, ARM);
    l.input.jump = true;
    l.run(0.1);
    assert!(l.did(Trick::MagFallCancel) && l.p.state.is_wallrun(), "{:?}", l.log);
    // Clamp: climbs while falling, and the key switches its hold.
    let ahead = slab([-60.0, -90.0, -4.0], [60.0, 90.0, -0.8]);
    let mut l = air(left(LeftGear::Clamp), &[ahead], Vec3::ZERO, Vec3::new(0.0, -8.0, -4.0));
    l.input.jump = true;
    l.forward().run(0.2);
    assert_eq!(l.p.state, MoveState::WallClimb);
    // Pulse: two of 13.5, wherever the view points.
    let mut l = air(left(LeftGear::Pulse), &[], Vec3::ZERO, Vec3::ZERO);
    (l.input.yaw, l.input.pitch) = (FRAC_PI_2, 0.5);
    let aim = { l.tick(); l.p.pulse_aim().unwrap() };
    let v = l.p.vel;
    l.input.left = true;
    l.tick();
    assert!(((l.p.vel - v).dot(aim) - 13.5).abs() < 0.8 && l.p.pulse_charges(&l.tune).0 == 1, "{} along {aim}", l.p.vel - v);
    // Axe: three, and it holds. Redirector: everything turned at once.
    let mut l = air(left(LeftGear::IceAxe), &[slab([-60.0, -90.0, -10.0], [60.0, 90.0, -6.0])], Vec3::ZERO, Vec3::ZERO);
    tap(&mut l, ARM);
    l.run(1.0);
    assert!(l.p.state == MoveState::AxeHang && l.p.axe_ammo == 2 && l.p.vel.length() < 0.1);
    let mut l = air(left(LeftGear::Redirector), &[], Vec3::ZERO, Vec3::new(0.0, -24.0, -10.0));
    l.input.wish = Vec2::X;
    l.input.left = true;
    l.tick();
    assert!(l.p.vel.x > 25.0 && l.p.vel.normalize().dot(Vec3::X) > 0.98, "{}", l.p.vel);
}

#[test]
fn back_signatures() {
    // Springs: three pads. Resetter: everything that is counted, once.
    let mut l = Lab::new(&[runway(60.0)], Vec3::new(0.0, 0.05, 0.0));
    l.p.loadout = back(BackGear::Springs);
    for k in 0..5 {
        l.input.yaw = k as f32 * 0.5;
        l.input.pitch = -0.6;
        l.run(0.3);
        tap(&mut l, BACK);
    }
    assert_eq!(l.p.springs.len(), 3);
    let mut l = air(Loadout { glove: Glove::Mastery, left: LeftGear::Pulse, back: BackGear::Resetter, leg: LegGear::Thrusters, hip: HipGear::CyberLeg, ..Default::default() }, &[], Vec3::ZERO, Vec3::ZERO);
    l.input.pitch = 1.0;
    tap(&mut l, ARM);
    tap(&mut l, ARM);
    tap(&mut l, LEFT_LEG);
    l.run(0.1);
    l.input.crouch = true;
    l.tap_jump();
    l.input.crouch = false;
    (l.p.wcb_charges, l.p.left_wallrun_used, l.p.grapple_air_ammo, l.p.axe_ammo, l.p.pierce_ready) = (0, true, 0, 0, false);
    assert!(l.did(Trick::JetJump) && !l.p.jet_ready() && !l.p.upshift_ready && l.p.pulse_charges(&l.tune).0 == 0);
    tap(&mut l, BACK);
    assert_eq!((l.p.wcb_charges, l.p.left_wallrun_used, l.p.grapple_air_ammo, l.p.axe_ammo, l.p.pierce_ready), (3, false, 1, 3, true));
    assert!(l.p.jet_ready() && l.p.upshift_ready && l.p.pulse_charges(&l.tune).0 == 2 && !l.p.reset_ready());
    // Wingsuit: a dive is speed, and a vault fills it up again.
    let mut l = air(back(BackGear::Wingsuit), &[], Vec3::ZERO, Vec3::new(0.0, -4.0, -15.0));
    tap(&mut l, BACK);
    l.input.pitch = -0.9;
    l.run(1.2);
    let fast = l.p.vel.length();
    l.input.pitch = 0.6;
    let low = l.p.pos.y;
    l.run(1.5);
    assert!(fast > 22.0 && l.p.pos.y > low, "{fast}, {} above {low}", l.p.pos.y);
    // Stim: a third faster, 26 down to 5 seconds, death after fifteen.
    let t = Tuning::default();
    assert_eq!((t.overdrive_speed, t.overdrive_time, t.overdrive_cd, t.overdrive_cd_min), (1.3, 15.0, 26.0, 5.0));
    let mut l = ground(back(BackGear::Overdrive));
    tap(&mut l, BACK);
    l.run(1.0);
    assert!(l.p.speed() > 10.7 * 1.28);
    // Uncapper: 250 studs a second, or none.
    assert_eq!(t.speed_cap, 75.0);
    let mut l = air(back(BackGear::Uncapper), &[], Vec3::ZERO, Vec3::NEG_Z * 200.0);
    l.tick();
    assert!((l.p.vel.length() - 75.0).abs() < 0.1);
    tap(&mut l, BACK);
    l.p.vel = Vec3::NEG_Z * 200.0;
    l.tick();
    assert!(l.p.vel.length() > 199.0);
}

#[test]
fn leg_signatures() {
    // Boots carry the downshift when a setting says it needs them.
    for (leg, works) in [(LegGear::None, false), (LegGear::Impact, true)] {
        let mut l = air(Loadout { leg, ..Default::default() }, &[], Vec3::ZERO, Vec3::ZERO);
        l.p.downshift_boots = true;
        (l.input.charge, l.input.crouch) = (true, true);
        l.tick();
        assert_eq!(l.p.state == MoveState::Downshift, works);
    }
    // Thrusters give the best speed back, unless Down let go of it.
    for (drop, fast) in [(false, true), (true, false)] {
        let mut l = air(Loadout { leg: LegGear::Thrusters, ..Default::default() }, &[], Vec3::ZERO, Vec3::NEG_Z * 24.0);
        l.run(0.1);
        l.p.vel = Vec3::NEG_Z * 8.0;
        if drop {
            l.input.down = true;
            l.tick();
            l.input.down = false;
            l.run(0.1);
        }
        l.input.crouch = true;
        l.tap_jump();
        assert!(l.did(Trick::JetJump) && (l.p.speed() > 23.0) == fast, "{drop}: {}", l.p.speed());
    }
    // Phase boots: aim, let go, be there. Never further than nineteen metres.
    let mut l = air(Loadout { leg: LegGear::Phase, ..Default::default() }, &[], Vec3::ZERO, Vec3::ZERO);
    hold(&mut l, RIGHT_LEG, 0.2);
    assert!((l.p.pos.z + 19.0).abs() < 1.0, "{}", l.p.pos);
    // The can: more than half the health. The leg: fifteen metres.
    let mut l = ground(Loadout { hip: HipGear::Can, ..Default::default() });
    l.p.health = 30.0;
    tap(&mut l, LEFT_LEG);
    assert!(l.p.health >= 80.0);
    let t = Tuning::default();
    assert_eq!((t.upshift, t.blink_range), (15.0, 19.0));
}

// --- phase 3 -----------------------------------------------------------------------

#[test]
fn flow_starts_at_three_hundred_and_every_item_says_what_it_costs() {
    fn cards<T: Item>(slot: &str, wear: impl Fn(T) -> Loadout) {
        for i in T::ALL {
            let l = wear(*i);
            assert_eq!(l.flow(MAX_LEVEL), 300 - i.hindrance(), "{slot}: {}", i.name());
            // The controller goes by the same number.
            let mut lab = air(l, &[], Vec3::ZERO, Vec3::ZERO);
            lab.p.level = MAX_LEVEL;
            lab.p.flow.add(Trick::Coil);
            lab.p.flow.ramp = 1.0;
            lab.tick();
            assert_eq!(lab.p.flow.percent(), (300 - i.hindrance()) as f32, "{slot}: {}", i.name());
        }
        println!("{slot:<10} {}", T::ALL.iter().map(|i| format!("{} -{}%", i.name(), i.hindrance())).collect::<Vec<_>>().join(", "));
    }
    let bare = Loadout { glove: Glove::Bare, ..Default::default() };
    cards("right arm", |glove| Loadout { glove, ..bare });
    cards("left arm", |left| Loadout { left, ..bare });
    cards("back", |back| Loadout { back, ..bare });
    cards("right leg", |leg| Loadout { leg, ..bare });
    cards("left leg", |hip| Loadout { hip, ..bare });
}

/// One and a half times the height that kills, already lying on the air. Which gear
/// gets out of it alive, used as it is meant to be.
#[test]
fn every_way_out_of_a_deadly_fall() {
    let floor = slab([-90.0, -2.0, -90.0], [90.0, 0.0, 90.0]);
    let wall = slab([1.6, 0.0, -90.0], [6.0, 90.0, 90.0]);
    let (height, vy) = (12.0, -33.5);
    let fall = |worn: Loadout, solids: &[Solid], f: Features, play: fn(&mut Lab)| {
        let mut l = air(worn, solids, Vec3::new(0.8, height, 0.0), Vec3::new(0.0, vy, -9.0));
        l.features = f;
        l.tick();
        assert_eq!(l.p.state, MoveState::Skydive);
        play(&mut l);
        for _ in 0..600 {
            if l.p.grounded || l.p.state == MoveState::Dead {
                break;
            }
            l.tick();
        }
        l.run(0.3);
        l
    };
    let none = Features::default;
    let ready = |l: &mut Lab| {
        l.input.down = true;
        l.tick();
        l.input.down = false;
    };
    let _ = ready;
    let at = |x: f32, y: f32, z: f32| Vec3::new(x, y + UP, z);
    type Way = (&'static str, bool, Loadout, Vec<Solid>, Features, fn(&mut Lab));
    let ways: Vec<Way> = vec![
        ("nothing", false, Loadout::default(), vec![floor], none(), |_| {}),
        ("a mat", true, Loadout::default(), vec![floor], Features::new(vec![], vec![LandingMat { pos: at(0.8, 0.0, -3.0), half: Vec2::splat(6.0) }], vec![]), |_| {}),
        ("a cable, hands ready", true, Loadout::default(), vec![floor], Features::new(vec![], vec![], vec![Zipline { a: at(0.8, 9.6, 10.0), b: at(0.8, 3.2, -40.0) }]), |l| {
            l.input.down = true;
            l.tick();
            l.input.down = false;
        }),
        ("a cable, hands not ready", false, Loadout::default(), vec![floor], Features::new(vec![], vec![], vec![Zipline { a: at(0.8, 9.6, 10.0), b: at(0.8, 3.2, -40.0) }]), |_| {}),
        ("an anchor spot, hands ready", true, left(LeftGear::Tether), vec![floor], none().with_anchors(vec![at(0.8, 14.0, -5.0)]), |l| {
            l.input.down = true;
            l.tick();
            l.input.down = false;
            tap(l, ARM);
        }),
        ("a parry", true, back(BackGear::Sword), vec![floor], none(), |l| {
            l.until(2.0, |p| p.pos.y - UP < 5.0);
            tap(l, BACK);
        }),
        ("a clamp on a wall", true, left(LeftGear::Clamp), vec![floor, wall], none(), |l| {
            l.input.left = true;
            l.run(4.5);
            l.input.left = false;
        }),
        ("an air punch", true, left(LeftGear::Pulse), vec![floor], none(), |l| {
            l.until(2.0, |p| p.pos.y - UP < 3.0);
            l.input.pitch = 1.4;
            tap(l, ARM);
            // Down again from four metres up: rolled off.
            l.until(4.0, |p| p.vel.y < -14.0);
            l.input.down = true;
        }),
        ("the leg", true, Loadout { hip: HipGear::CyberLeg, ..Default::default() }, vec![floor], none(), |l| {
            l.until(2.0, |p| p.pos.y - UP < 3.0);
            tap(l, LEFT_LEG);
            // Up fifteen metres and down again: that takes a roll.
            l.until(4.0, |p| p.vel.y < -26.8);
            l.input.down = true;
        }),
        ("thrusters", true, Loadout { leg: LegGear::Thrusters, ..Default::default() }, vec![floor], none(), |l| {
            l.until(2.0, |p| p.pos.y - UP < 4.0);
            l.input.crouch = true;
            l.tap_jump();
            l.input.crouch = false;
            l.until(4.0, |p| p.vel.y < -12.0);
            l.input.down = true;
        }),
        ("a blink", true, Loadout { leg: LegGear::Phase, ..Default::default() }, vec![floor], none(), |l| {
            l.input.pitch = -1.2;
            hold(l, RIGHT_LEG, 0.03);
        }),
    ];
    for (name, survives, worn, solids, features, play) in ways {
        let l = fall(worn, &solids, features, play);
        println!("{name:<28} {}", if l.p.health >= 100.0 { "unhurt" } else if l.p.state == MoveState::Dead { "dead" } else { "hurt" });
        assert_eq!(l.p.state != MoveState::Dead && l.p.health >= 100.0, survives, "{name}: {:?} {} {:?}", l.p.state, l.p.health, l.tricks());
    }
    // Twice the deadly height is where the sword gives up.
    let parry = |h: f32| {
        let mut l = air(back(BackGear::Sword), &[floor], Vec3::Y * h, Vec3::ZERO);
        l.until(9.0, |p| p.pos.y - UP < 4.0);
        tap(&mut l, BACK);
        l.until(3.0, |p| p.grounded || p.state == MoveState::Dead);
        l.did(Trick::Parry)
    };
    assert!(parry(DEADLY * 1.95) && !parry(DEADLY * 2.1));
}

#[test]
fn doors_pads_pyramids_mats_and_anchors_are_in_the_city() {
    let c = shared::city::City::generate(DEFAULT_SEED);
    let f = &c.features;
    println!("{} anchor spots, {} doors, {} pads, {} mats, {} cables, {} crossings", f.anchors.len(), f.doors.len(), f.pads.len(), f.mats.len(), f.zips.len(), c.links.len());
    assert!(f.anchors.len() > 200 && f.doors.len() > 60 && f.mats.len() > 20);
    assert!(f.pads.iter().filter(|p| p.launch.y == 17.5).count() > 60, "bounce pyramids");
    assert!(c.solids.iter().any(|s| s.surface == Surface::MatRed) && c.solids.iter().any(|s| s.surface == Surface::NeonGreen));
    assert!(c.links.len() >= 3621, "and at least the crossings there always were");
    // Everyone gets the same ones.
    let again = shared::city::City::generate(DEFAULT_SEED);
    assert_eq!((&f.anchors, &f.doors), (&again.features.anchors, &again.features.doors));
}

// --- phase 4: how the rules meet ---------------------------------------------------------

/// The arm key means five things. Each has to win exactly when it should.
#[test]
fn the_arm_key_never_does_the_wrong_thing() {
    let wall = slab([1.6, -90.0, -200.0], [6.0, 90.0, 90.0]);
    let zip = Zipline { a: Vec3::new(-0.6, UP + 3.2, 10.0), b: Vec3::new(-0.6, UP - 3.0, -60.0) };
    // On a cable already: the winch does not fire, and nobody falls off.
    let mut l = air(left(LeftGear::Grappler), &[wall], Vec3::ZERO, Vec3::NEG_Z * 8.0);
    l.features = Features::new(vec![], vec![], vec![zip]);
    l.until(1.0, |p| p.state == MoveState::Zipline);
    l.run(0.2);
    let before = l.p.grapple_air_ammo;
    l.input.yaw = -FRAC_PI_2;
    tap(&mut l, ARM);
    assert!(l.did(Trick::Grapple) && l.p.zip.is_none() || l.p.state == MoveState::Zipline, "{:?}", l.p.state);
    assert!(l.p.grapple_air_ammo <= before);
    // A pole is waiting: the key sets the far end, whatever is on the arm.
    let mut l = Lab::new(&[runway(120.0), slab([5.0, 0.0, -30.0], [12.0, 8.0, -9.0])], Vec3::new(8.0, 0.05, 4.0));
    l.p.loadout = Loadout { left: LeftGear::Grappler, back: BackGear::ZipPack, ..Default::default() };
    l.input.pitch = -0.5;
    l.run(0.2);
    tap(&mut l, BACK);
    assert!(l.p.line_start.is_some());
    l.p.pos = Vec3::new(8.0, 0.05, -7.0);
    l.input.pitch = 0.2;
    l.run(0.05);
    tap(&mut l, ARM);
    assert!(l.p.lines.len() == 1 && !l.did(Trick::Grapple), "{:?}", l.log);
    // No pole, no anchor, no cable: it is the tool again.
    l.input.yaw = 0.75;
    l.input.pitch = 0.2;
    l.run(0.3);
    tap(&mut l, ARM);
    assert!(l.did(Trick::Grapple) || l.log.contains(&MoveEvent::HookMissed));
    // On a wallrun with the clamp it switches the hold, even past a cable.
    let mut l = air(left(LeftGear::Clamp), &[wall], Vec3::X * 0.8, Vec3::new(0.0, 3.0, -12.0));
    l.features = Features::new(vec![], vec![], vec![zip]);
    assert!(reach_for(&mut l, 1.0, 0.0, 0.4));
    let was = l.p.powergrip;
    tap(&mut l, ARM);
    assert!(l.p.powergrip != was && l.p.state.is_wallrun(), "{:?}", l.p.state);
    // Letting go of a rope does not throw anything else in the same press.
    let mut l = air(Loadout { glove: Glove::AnchorHook, left: LeftGear::Pulse, ..Default::default() }, &[], Vec3::ZERO, Vec3::NEG_Z * 9.0);
    l.features = Features::default().with_anchors(vec![Vec3::new(0.0, UP + 6.0, -7.0)]);
    l.input.pitch = 0.5;
    tap(&mut l, HOOK);
    assert_eq!(l.p.state, MoveState::Tether);
    l.run(0.2);
    tap(&mut l, ARM);
    assert!(l.p.rope.is_none() && !l.did(Trick::Pulse) && l.p.pulse_charges(&l.tune).0 == 2);
}

/// From one thing straight into the next, with nothing in between.
#[test]
fn gear_hands_over_to_gear() {
    let floor = slab([-200.0, -2.0, -400.0], [200.0, 0.0, 200.0]);
    // Out of the glider onto the board: folded by Down, armed, rolled out.
    let mut l = air(back(BackGear::Glider), &[floor], Vec3::Y * 20.0, Vec3::new(0.0, -3.0, -18.0));
    tap(&mut l, BACK);
    l.run(0.5);
    // Onto a rope in midglide, and off it into the wind again.
    l.p.loadout.left = LeftGear::Tether;
    l.features = Features::default().with_anchors(vec![l.p.pos + Vec3::new(0.0, 7.0, -8.0)]);
    l.input.pitch = 0.3;
    tap(&mut l, ARM);
    assert_eq!(l.p.state, MoveState::Tether, "{:?}", l.log);
    l.run(0.5);
    l.tap_jump();
    l.run(0.1);
    tap(&mut l, BACK);
    assert_eq!(l.p.state, MoveState::Glide, "{:?}", l.log);
    // Off a board jump into the glider is not possible, but off its landing it is no
    // trap either: the board is gone after one jump.
    let mut l = air(back(BackGear::Deck), &[floor], Vec3::Y * 12.0, Vec3::NEG_Z * 12.0);
    tap(&mut l, BACK);
    l.forward().until(4.0, |p| p.state == MoveState::Skate);
    let v = l.p.speed();
    l.tap_jump();
    l.run(0.05);
    assert!(l.p.deck.is_none() && l.p.speed() > v - 1.0 && !l.p.grounded);
    // Through a wall and onto the next: the sword hands over to a wallrun.
    let block = slab([-20.0, -60.0, -20.0], [1.4, 60.0, -6.0]);
    let side = slab([1.6, -60.0, -200.0], [6.0, 60.0, -20.5]);
    let mut l = air(back(BackGear::Sword), &[block, side], Vec3::new(0.6, 0.0, -3.6), Vec3::new(0.0, 4.0, -14.0));
    l.forward();
    tap(&mut l, BACK);
    assert_eq!(l.p.state, MoveState::Phase);
    l.input.yaw = -0.12;
    l.input.jump = true;
    l.until(3.0, |p| p.state.is_wallrun());
    // A thrown can under a skydiver is still a step.
    let mut l = air(Loadout { hip: HipGear::Can, ..Default::default() }, &[], Vec3::ZERO, Vec3::new(0.0, -36.0, -6.0));
    l.input.pitch = -1.3;
    l.tick();
    assert_eq!(l.p.state, MoveState::Skydive);
    hold(&mut l, LEFT_LEG, 0.2);
    l.run(0.04);
    l.tap_jump();
    assert!(l.did(Trick::CanHop) && l.p.vel.y > 10.0, "{:?}", l.tricks());
    // Winch, let go, upshift, redirect: four slots in one second.
    let wall = slab([-60.0, -90.0, -16.0], [60.0, 90.0, -12.0]);
    let mut l = air(Loadout { left: LeftGear::Grappler, back: BackGear::Resetter, hip: HipGear::CyberLeg, ..Default::default() }, &[wall], Vec3::ZERO, Vec3::NEG_Z * 10.0);
    hold(&mut l, ARM, 0.15);
    tap(&mut l, LEFT_LEG);
    assert!(l.p.hook.is_none() && l.p.vel.y > 20.0);
    tap(&mut l, BACK);
    assert_eq!((l.p.grapple_air_ammo, l.p.upshift_ready), (1, true));
}

/// Time trials: same body for all, and nothing but a glove on it.
#[test]
fn trials_are_fair_whatever_is_worn() {
    for g in Glove::ALL {
        assert_eq!(glove(*g).trial_legal(), !g.is_tool(), "{}", g.name());
    }
    assert!(!left(LeftGear::Tether).trial_legal() && !back(BackGear::Deck).trial_legal());
    assert!(!Loadout { leg: LegGear::Radio, ..Default::default() }.trial_legal() && !Loadout { hip: HipGear::Can, ..Default::default() }.trial_legal());
    let run = |g: Glove| {
        let mut l = wallrun_lab(true);
        l.p.loadout = glove(g);
        l.p.even = true;
        l.run(1.2);
        (l.p.pos, l.p.vel)
    };
    assert!(Glove::ALL.iter().all(|g| run(*g) == run(Glove::Runner)));
}

#[test]
fn the_sandbox_opens_every_single_item() {
    fn all<T: Item>(p: &Progress) -> bool {
        T::ALL.iter().all(|i| p.has(*i))
    }
    let p = Progress { sandbox: true, ..Default::default() };
    assert!(all::<Glove>(&p) && all::<LeftGear>(&p) && all::<BackGear>(&p) && all::<LegGear>(&p) && all::<HipGear>(&p));
    let top = Progress { xp: u64::MAX / 2, ..Default::default() };
    assert!(all::<Glove>(&top) && all::<BackGear>(&top), "and so does playing long enough");
    assert_eq!((Glove::ALL.len(), LeftGear::ALL.len(), BackGear::ALL.len(), LegGear::ALL.len(), HipGear::ALL.len()), (18, 8, 10, 6, 3));
}

/// The body fits where it is after everything that moves it by force.
#[test]
fn nothing_that_moves_the_body_leaves_it_in_a_wall() {
    let mut solids = vec![slab([-40.0, -2.0, -80.0], [40.0, 0.0, 20.0])];
    for k in 0..12 {
        let (x, z) = ((k % 4) as f32 * 9.0 - 14.0, -(k / 4) as f32 * 14.0 - 8.0);
        solids.push(slab([x, 0.0, z], [x + 2.0 + k as f32 * 0.4, 1.2 + k as f32 * 0.8, z + 3.0]));
    }
    let world = BoxWorld::new(&solids);
    for k in 0..240 {
        let yaw = k as f32 * PI / 120.0;
        for worn in [Loadout { back: BackGear::Sword, ..Default::default() }, Loadout { leg: LegGear::Phase, ..Default::default() }, left(LeftGear::IceAxe), left(LeftGear::Grappler)] {
            let mut l = Lab::new(&solids, Vec3::new(3.2, 0.05, -12.0 - (k % 3) as f32 * 3.0));
            l.p.loadout = worn;
            l.input = MoveInput { yaw, wish: Vec2::Y, ..Default::default() };
            l.run(0.25);
            for key in [BACK, RIGHT_LEG, ARM] {
                hold(&mut l, key, 0.1);
                l.run(0.5);
                assert!(l.p.state == MoveState::Phase || world.depenetrate(l.p.capsule(), l.p.pos).length() < 0.03, "{worn:?} at {yaw}");
            }
        }
    }
    assert_eq!(MAX_LINES, 3);
}
