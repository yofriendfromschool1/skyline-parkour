//! Every piece of gear with every other, thrown at a small world full of things to
//! use. Nothing may be left behind when one thing ends and the next begins.

mod common;
use common::*;
use shared::glam::{Vec2, Vec3};
use shared::loadout::*;
use shared::movement::*;
use shared::protocol::{MAX_LINES, MAX_SPRINGS};
use shared::rng::Rng;
use shared::world::*;
use shared::{BoxWorld, SIM_DT};
use std::f32::consts::PI;

const UP: f32 = 200.0;

/// Roofs, a street far below, walls, props, and one of everything there is.
fn playground() -> (Vec<Solid>, Features) {
    let v = |x: f32, y: f32, z: f32| Vec3::new(x, y + UP, z);
    let mut solids = vec![
        slab([-70.0, UP - 42.0, -120.0], [70.0, UP - 40.0, 60.0]),
        slab([-16.0, UP - 30.0, -20.0], [16.0, UP, 20.0]),
        slab([-16.0, UP - 30.0, -70.0], [16.0, UP - 4.0, -34.0]),
        slab([16.5, UP - 30.0, -60.0], [30.0, UP + 26.0, 10.0]),
        slab([-40.0, UP - 30.0, -60.0], [-28.0, UP + 14.0, 10.0]),
    ];
    for (x, z, h) in [(-6.0, -6.0, 1.0), (4.0, 4.0, 0.9), (8.0, -12.0, 2.6), (-9.0, 9.0, 1.2), (2.0, -48.0, -3.0)] {
        solids.push(slab([x, UP - 5.0, z], [x + 2.4, UP + h, z + 1.6]));
    }
    let f = Features::new(
        vec![Pad { pos: v(-12.0, 0.0, 0.0), radius: 1.0, launch: Vec3::Y * 16.0 }],
        vec![LandingMat { pos: v(0.0, -40.0, -27.0), half: Vec2::new(12.0, 5.0) }],
        vec![Zipline { a: v(10.0, 6.0, 18.0), b: v(-6.0, -1.0, -50.0) }, Zipline { a: v(-22.0, 10.0, 8.0), b: v(-20.0, -20.0, -58.0) }],
    )
    .with_anchors(vec![v(0.0, 7.0, -27.0), v(-22.0, 5.0, -8.0), v(10.0, 9.0, -40.0)])
    .with_doors(vec![Door { pos: v(0.0, 0.0, -10.0), normal: Vec3::Z, half_width: 1.0, height: 2.2, kind: DoorKind::Red }]);
    (solids, f)
}

/// What has to be true after every single tick, whatever is worn.
fn check(p: &PlayerSim, world: &BoxWorld, tune: &Tuning, what: &str) {
    let s = p.state;
    assert!(p.pos.is_finite() && p.vel.is_finite(), "{what}: not a number in {s:?}");
    if s != MoveState::Phase {
        let stuck = world.depenetrate(p.capsule(), p.pos).length();
        assert!(stuck < 0.05, "{what}: {stuck} inside something in {s:?} at {}", p.pos);
    }
    // Nothing keeps holding on once the body does something else.
    assert_eq!(p.hook.is_some(), s == MoveState::Swing, "{what}: winch in {s:?}");
    assert_eq!(p.rope.is_some(), matches!(s, MoveState::Tether | MoveState::AxeHang), "{what}: rope in {s:?}");
    assert_eq!(p.zip.is_some(), s == MoveState::Zipline, "{what}: cable in {s:?}");
    assert!(p.deck.is_none() || s == MoveState::Skate || s.is_air(), "{what}: on the deck in {s:?}");
    assert!(s != MoveState::Skate || p.deck.is_some(), "{what}: skating on nothing");
    // Gear only does what is worn.
    let l = p.loadout;
    assert!(s != MoveState::Glide || l.back == BackGear::Glider, "{what}: gliding on {:?}", l.back);
    assert!(s != MoveState::Wingsuit || l.back == BackGear::Wingsuit, "{what}");
    assert!(p.lines.is_empty() || l.back == BackGear::ZipPack, "{what}");
    assert!(p.springs.len() <= MAX_SPRINGS && p.lines.len() <= MAX_LINES, "{what}");
    assert!(!p.scoped || l.leg == LegGear::Scope, "{what}");
    // Budgets stay budgets.
    assert!(p.grapple_air_ammo <= HOOK_AIR && p.axe_ammo <= AXE_AIR && p.wcb_charges <= p.powers().boosts, "{what}");
    // And the limit holds for everyone who has not taken it off.
    assert!(p.uncapped || p.vel.length() <= tune.speed_cap + 0.1, "{what}: {} m/s", p.vel.length());
    assert!((0.0..=100.0).contains(&p.health), "{what}: health {}", p.health);
}

/// Somewhere in the open, on a roof or above it.
fn somewhere(r: &mut Rng, world: &BoxWorld) -> Vec3 {
    loop {
        let p = Vec3::new(r.range(-10.0, 10.0), UP + r.range(0.1, 25.0), r.range(-16.0, 16.0));
        if !world.overlaps(STAND, p) {
            return p;
        }
    }
}

fn mash(r: &mut Rng, yaw: &mut f32) -> MoveInput {
    *yaw += r.range(-1.2, 1.2);
    MoveInput {
        wish: if r.chance(0.8) { Vec2::new(r.range(-0.6, 0.6), 1.0) } else { Vec2::new(r.range(-1.0, 1.0), r.range(-1.0, 1.0)) },
        yaw: *yaw,
        pitch: r.range(-1.2, 1.1),
        jump: r.chance(0.45),
        down: r.chance(0.30),
        crouch: r.chance(0.15),
        charge: r.chance(0.25),
        rmb: false,
        walk: r.chance(0.05),
        swap: r.chance(0.10),
        left: r.chance(0.40),
        right: r.chance(0.30),
        back: r.chance(0.35),
        leg: r.chance(0.30),
        hip: r.chance(0.30),
        quickturn: r.chance(0.05),
        interact: r.chance(0.05),
    }
}

#[test]
fn no_mix_of_gear_leaves_anything_behind() {
    let (solids, features) = playground();
    let world = BoxWorld::new(&solids);
    let tune = Tuning::default();
    // Every left arm with every back, the rest dealt round so each comes up often.
    let mut outfits = vec![];
    for (i, &left) in LeftGear::ALL.iter().enumerate() {
        for (j, &back) in BackGear::ALL.iter().enumerate() {
            let k = i * 7 + j * 3;
            outfits.push(Loadout { glove: Glove::ALL[(k + i) % Glove::ALL.len()], left, back, leg: LegGear::ALL[(k + j) % LegGear::ALL.len()], hip: HipGear::ALL[(i + j) % HipGear::ALL.len()], ..Default::default() });
        }
    }
    let seen = std::thread::scope(|s| {
        let jobs: Vec<_> = outfits
            .chunks(outfits.len().div_ceil(8))
            .map(|some| {
                let (world, features, tune) = (&world, &features, &tune);
                s.spawn(move || {
                    let mut seen = vec![];
                    for l in some {
                        for seed in 0..24u64 {
                            let mut r = Rng::new(seed * 977 + l.left as u64 * 31 + l.back as u64);
                            let mut p = PlayerSim::new(somewhere(&mut r, world), 0.0);
                            p.loadout = *l;
                            p.vault_mode = if seed % 2 == 0 { VaultMode::Speed } else { VaultMode::Monkey };
                            p.downshift_mode = DownshiftMode::ALL[seed as usize / 2 % 2];
                            p.axe_tap = seed % 3 != 0;
                            let mut yaw = r.range(-PI, PI);
                            for _ in 0..70 {
                                let input = mash(&mut r, &mut yaw);
                                for _ in 0..r.below(16) + 1 {
                                    p.step(&input, world, features, tune, SIM_DT);
                                    check(&p, world, tune, &format!("{:?}/{:?}/{:?}/{:?}/{:?} seed {seed}", l.glove, l.left, l.back, l.leg, l.hip));
                                    if !seen.contains(&p.state) {
                                        seen.push(p.state);
                                    }
                                }
                                p.events.clear();
                            }
                        }
                    }
                    seen
                })
            })
            .collect();
        jobs.into_iter().flat_map(|j| j.join().unwrap()).collect::<Vec<_>>()
    });
    // It proves nothing unless all of it really happened.
    use MoveState::*;
    for s in [Run, Air, Coil, Slide, Roll, Vault, Mantle, WallrunL, WallrunR, WallClimb, Zipline, Swing, WallSlide, Glide, Wingsuit, Skydive, Tether, AxeHang, Skate, Phase, Downshift, Boost, Dead] {
        assert!(seen.contains(&s), "{s:?} never came up");
    }
}

/// Changing clothes in the middle of using them.
#[test]
fn taking_gear_off_ends_what_it_was_doing() {
    let (solids, features) = playground();
    let world = BoxWorld::new(&solids);
    let tune = Tuning::default();
    let mut r = Rng::new(5);
    for round in 0..1500 {
        let any = |r: &mut Rng| Loadout {
            glove: Glove::ALL[r.below(Glove::ALL.len())],
            left: LeftGear::ALL[r.below(LeftGear::ALL.len())],
            back: BackGear::ALL[r.below(BackGear::ALL.len())],
            leg: LegGear::ALL[r.below(LegGear::ALL.len())],
            hip: HipGear::ALL[r.below(HipGear::ALL.len())],
            ..Default::default()
        };
        let mut p = PlayerSim::new(somewhere(&mut r, &world), 0.0);
        let mut yaw = r.range(-PI, PI);
        for k in 0..40 {
            if k % 8 == 0 {
                p.loadout = any(&mut r);
            }
            let input = mash(&mut r, &mut yaw);
            for _ in 0..r.below(14) + 1 {
                p.step(&input, &world, &features, &tune, SIM_DT);
                check(&p, &world, &tune, &format!("round {round}, wearing {:?}", p.loadout));
            }
            p.events.clear();
        }
    }
}
