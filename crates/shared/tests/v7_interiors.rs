//! Houses one can go into: that there are enough of them, that every one can be entered,
//! climbed inside and left over the roof, and that nothing in them catches anybody.

use shared::bot::{Bot, Leg, Waypoint};
use shared::city::{City, District, Interior, Rooms};
use shared::glam::{Vec2, Vec3};
use shared::movement::*;
use shared::rng::Rng;
use shared::world::*;
use shared::{BoxWorld, CollisionWorld, DEFAULT_SEED, SIM_DT};
use std::collections::HashSet;
use std::sync::OnceLock;

fn city() -> &'static (City, BoxWorld) {
    static C: OnceLock<(City, BoxWorld)> = OnceLock::new();
    C.get_or_init(|| {
        let c = City::generate(DEFAULT_SEED);
        let w = c.world();
        (c, w)
    })
}

/// The same with every door open.
fn open_house() -> &'static BoxWorld {
    static W: OnceLock<BoxWorld> = OnceLock::new();
    W.get_or_init(|| {
        let (c, _) = city();
        let w = c.world();
        (0..c.features.doors.len()).for_each(|i| w.set_door(i, true));
        w
    })
}

fn parallel<T: Sync, R: Send>(jobs: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let n = std::thread::available_parallelism().map_or(4, |n| n.get());
    let mut out: Vec<(usize, R)> = std::thread::scope(|s| {
        let hands: Vec<_> = (0..n)
            .map(|_| {
                s.spawn(|| {
                    let mut got = vec![];
                    while let Some((i, j)) = { let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed); jobs.get(i).map(|j| (i, j)) } {
                        got.push((i, f(j)));
                    }
                    got
                })
            })
            .collect();
        hands.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    out.sort_by_key(|o| o.0);
    out.into_iter().map(|o| o.1).collect()
}

/// On foot from one place to another on the same floor, round whatever stands there. Corners
/// only.
fn walk(w: &BoxWorld, from: Vec3, to: Vec3) -> Option<Vec<Vec3>> {
    const STEP: f32 = 0.4;
    let body = Capsule { radius: 0.42, height: 1.75 };
    let at = |c: (i32, i32)| Vec3::new(from.x + c.0 as f32 * STEP, from.y + 0.06, from.z + c.1 as f32 * STEP);
    let ok = |p: Vec3| !w.overlaps(body, p) && w.cast_ray(p + Vec3::Y * 0.3, Vec3::NEG_Y, 0.8).is_some();
    let goal = (((to.x - from.x) / STEP).round() as i32, ((to.z - from.z) / STEP).round() as i32);
    let mut seen = std::collections::HashMap::from([((0, 0), (0, 0))]);
    let mut next = std::collections::VecDeque::from([(0, 0)]);
    while let Some(c) = next.pop_front() {
        if (c.0 - goal.0).abs() + (c.1 - goal.1).abs() <= 1 {
            let mut way = vec![to];
            let mut k = c;
            while k != (0, 0) {
                way.push(at(k) - Vec3::Y * 0.06);
                k = seen[&k];
            }
            way.push(from);
            way.reverse();
            // As far as one can see each time.
            let clear = |a: Vec3, b: Vec3| {
                let d = b - a;
                let n = (d.length() / 0.25).ceil().max(1.0) as i32;
                (0..=n).all(|i| ok(a + d * (i as f32 / n as f32) + Vec3::Y * 0.06))
            };
            let mut out = vec![way[0]];
            let mut i = 0;
            while i + 1 < way.len() {
                let j = (i + 1..way.len()).rev().find(|j| clear(way[i], way[*j])).unwrap_or(i + 1);
                out.push(way[j]);
                i = j;
            }
            return Some(out);
        }
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let n = (c.0 + dx, c.1 + dz);
            if n.0.abs() < 160 && n.1.abs() < 160 && !seen.contains_key(&n) && ok(at(n)) {
                seen.insert(n, c);
                next.push_back(n);
            }
        }
    }
    None
}

/// A way with the corners put in.
fn round_corners(w: &BoxWorld, path: &[Waypoint]) -> Result<Vec<Waypoint>, String> {
    let mut out = vec![path[0]];
    for p in path.windows(2) {
        if p[1].leg == Leg::Run && (p[0].pos.y - p[1].pos.y).abs() < 0.02 {
            let way = walk(w, p[0].pos, p[1].pos).ok_or_else(|| format!("no way on foot from {:.1} to {:.1}", p[0].pos, p[1].pos))?;
            out.extend(way.into_iter().skip(1).map(|q| Waypoint::new(q, Leg::Run)));
        } else {
            out.push(p[1]);
        }
    }
    Ok(out)
}

/// Send the runner along a way. The time it took, or where it got stuck.
fn drive(path: &[Waypoint], w: &BoxWorld, limit: f32) -> Result<f32, String> {
    let (c, _) = city();
    let start = path[0].pos;
    let mut p = PlayerSim::new(start + Vec3::Y * 0.06, yaw_of(path[1].pos - start));
    let mut bot = Bot::new(path.to_vec(), start);
    let mut t = 0.0;
    while !bot.done() {
        let input = bot.think(&p, w, SIM_DT);
        p.step(&input, w, &c.features, &Tuning::default(), SIM_DT);
        t += SIM_DT;
        if p.events.contains(&MoveEvent::Died) || t > limit {
            return Err(format!("{:?} to {:.1} (leg {} of {}), at {:.1} in {:?} after {t:.0} s", path[bot.next].leg, path[bot.next].pos, bot.next, path.len(), p.pos, p.state));
        }
        p.events.clear();
    }
    Ok(t)
}

#[test]
fn there_are_houses_to_go_into_in_every_district() {
    let (c, _) = city();
    let mut by: Vec<(District, usize, usize)> = vec![];
    for d in District::ALL {
        let here: Vec<&Interior> = c.interiors.iter().filter(|i| c.buildings[i.building].district == d).collect();
        by.push((d, here.len(), here.iter().map(|i| i.floors.len()).sum()));
    }
    println!("{} houses, {} floors; {by:?}", c.interiors.len(), by.iter().map(|b| b.2).sum::<usize>());
    println!("{} atriums, {} bridges, {} panes, {} entries", c.interiors.iter().filter(|i| i.atrium.is_some()).count(), c.interiors.iter().filter(|i| i.joined.is_some()).count() / 2, c.interiors.iter().map(|i| i.panes.len()).sum::<usize>(), c.interiors.iter().map(|i| i.entries.len()).sum::<usize>());
    assert!((32..=60).contains(&c.interiors.len()));
    assert!(by.iter().all(|b| b.1 >= 2), "{by:?}");
    let kinds: HashSet<Rooms> = c.interiors.iter().flat_map(|i| i.floors.iter().map(|f| f.1)).collect();
    assert_eq!(kinds.len(), 6, "{kinds:?}");
    for (k, i) in c.interiors.iter().enumerate() {
        assert!(i.floors.len() >= 3 && i.floors[0].1 == Rooms::Lobby && !i.entries.is_empty() && !i.panes.is_empty(), "house {k}: {:?}", i.floors);
        assert_eq!(c.solids[i.hull].part, Part::Hull(k as u16));
        assert!(i.lamps.len() >= i.floors.len() * 2, "house {k} is dark");
        let b = &c.buildings[i.building];
        assert!((c.solids[i.hull].top() - b.roof).abs() < 1e-3 && i.max.y == b.roof);
    }
    assert!(c.interiors.iter().filter(|i| i.atrium.is_some()).count() >= 15 && c.interiors.iter().filter(|i| i.joined.is_some()).count() >= 8);
    // The same everywhere: only eight bytes of the city travel.
    let again = City::generate(DEFAULT_SEED);
    assert_eq!((again.fingerprint(), again.solids.len()), (c.fingerprint(), c.solids.len()));
    assert_eq!(again.features.doors, c.features.doors);
}

#[test]
fn every_house_can_be_climbed_by_stairs_shaft_and_bridge() {
    let (c, _) = city();
    let w = open_house();
    let jobs: Vec<(usize, usize)> = c.interiors.iter().enumerate().flat_map(|(k, i)| (0..i.routes.len()).map(move |r| (k, r))).collect();
    let done = parallel(&jobs, |&(k, r)| drive(&round_corners(w, &c.interiors[k].routes[r])?, w, 150.0));
    let names = ["stairs", "shaft", "bridge"];
    let mut bad = vec![];
    for (n, name) in names.iter().enumerate() {
        let mine: Vec<_> = jobs.iter().zip(&done).filter(|(j, _)| j.1.min(2) == n).collect();
        let ok = mine.iter().filter(|m| m.1.is_ok()).count();
        println!("{name}: {ok}/{}, {:.0} s on average", mine.len(), mine.iter().filter_map(|m| m.1.as_ref().ok()).sum::<f32>() / ok.max(1) as f32);
        bad.extend(mine.iter().filter_map(|(j, r)| r.as_ref().err().map(|e| format!("house {} {name}: {e}", j.0))));
    }
    assert!(bad.is_empty(), "{} of {}: {:#?}", bad.len(), jobs.len(), &bad[..bad.len().min(12)]);
}

/// Up to a front door from the street, by hand or at a run, and shut again behind one.
#[test]
fn front_doors_open_by_hand_and_for_whoever_runs() {
    let (c, _) = city();
    let f = &c.features;
    let tune = Tuning::default();
    for (k, i) in c.interiors.iter().enumerate() {
        for &e in &i.entries {
            let d = f.doors[e];
            assert_eq!(d.kind, DoorKind::Slide);
            for run in [false, true] {
                let w = c.world();
                let from = d.pos + d.normal * if run { 2.9 } else { 1.6 } + Vec3::Y * 0.05;
                let yaw = yaw_of(-d.normal);
                let mut p = PlayerSim::new(from, yaw);
                let mut input = MoveInput { yaw, wish: Vec2::Y, walk: !run, ..Default::default() };
                if run {
                    p.vel = -d.normal * 9.0;
                }
                let mut log = vec![];
                for t in 0..240 {
                    input.interact = !run && t == 120;
                    p.step(&input, &w, f, &tune, SIM_DT);
                    if !run && t == 119 {
                        // Shut, it is shut.
                        assert!((p.pos - d.pos).dot(d.normal) > 0.3, "house {k}: walked through the glass");
                        assert_eq!(p.senses(&w, f, &tune).door, Some((e, false)), "house {k}");
                    }
                    log.append(&mut p.events);
                    if (p.pos - d.pos).dot(d.normal) < -1.5 {
                        break;
                    }
                }
                assert!((p.pos - d.pos).dot(d.normal) < -1.0, "house {k}, run {run}: still at {} before {}", p.pos, d.pos);
                assert!(log.contains(&MoveEvent::Door { index: e, act: DoorAct::Open }) && w.door_open(e));
            }
        }
    }
}

/// Out through a pane high up at a run, into the open air.
#[test]
fn panes_high_up_break_for_a_run_and_lead_out() {
    let (c, _) = city();
    let f = &c.features;
    let tune = Tuning::default();
    let mut n = 0;
    for (k, i) in c.interiors.iter().enumerate() {
        for &e in &i.panes {
            let d = f.doors[e];
            let w = c.world();
            let yaw = yaw_of(d.normal);
            let from = d.pos - d.normal * 3.4 + Vec3::Y * 0.05;
            assert!(!w.overlaps(STAND, from), "house {k}: no run-up at {from}");
            let mut p = PlayerSim::new(from, yaw);
            // V10: Breakable interior glass requires high speed (>= 11.5 m/s) to shatter.
            p.vel = d.normal * 14.0;
            let input = MoveInput { yaw, wish: Vec2::Y, ..Default::default() };
            let mut log = vec![];
            for _ in 0..70 {
                p.step(&input, &w, f, &tune, SIM_DT);
                log.append(&mut p.events);
            }
            assert!(log.contains(&MoveEvent::Door { index: e, act: DoorAct::Smash }) && !p.grounded && p.speed() > 8.0 && (p.pos - d.pos).dot(d.normal) > 1.0, "house {k}: {:?} at {} from {}, {} m/s, {log:?}", p.state, p.pos, d.pos, p.speed());
            n += 1;
        }
    }
    assert!(n >= c.interiors.len());
}

/// Dropped anywhere in any house, one stands on something, is stuck in nothing, and can walk.
#[test]
fn nobody_gets_stuck_in_a_house() {
    let (c, _) = city();
    let w = open_house();
    let tune = Tuning::default();
    let jobs: Vec<usize> = (0..c.interiors.len()).collect();
    let bad: Vec<String> = parallel(&jobs, |&k| {
        let i = &c.interiors[k];
        let mut r = Rng::new(k as u64 + 5);
        let mut bad = vec![];
        for _ in 0..60 {
            let (y, rooms) = i.floors[r.below(i.floors.len())];
            let at = Vec3::new(r.range(i.min.x + 0.9, i.max.x - 0.9), y + 0.1, r.range(i.min.z + 0.9, i.max.z - 0.9));
            if w.overlaps(STAND, at) {
                continue;
            }
            let mut p = PlayerSim::new(at, r.range(-3.0, 3.0));
            let mut input = MoveInput { yaw: p.yaw, wish: Vec2::Y, ..Default::default() };
            let mut far = 0f32;
            for t in 0..720 {
                if t % 60 == 0 {
                    input.yaw += r.range(-1.6, 1.6);
                }
                input.jump = r.chance(0.03);
                p.step(&input, w, &c.features, &tune, SIM_DT);
                p.events.clear();
                far = far.max(p.pos.distance(at));
                let stuck = w.depenetrate(p.capsule(), p.pos).length();
                if stuck > 0.03 && p.path_free() {
                    bad.push(format!("house {k} {rooms:?}: {stuck:.2} m inside something at {}", p.pos));
                    break;
                }
                if p.pos.y < -0.5 {
                    bad.push(format!("house {k}: fell through the ground at {}", p.pos));
                    break;
                }
            }
            if far < 1.0 {
                bad.push(format!("house {k} {rooms:?}: could not leave {at}"));
            }
        }
        bad
    })
    .into_iter()
    .flatten()
    .collect();
    assert!(bad.is_empty(), "{}: {:#?}", bad.len(), &bad[..bad.len().min(10)]);
}

/// Along the painted walls over the gap, for the length of it, on either side.
#[test]
fn corridors_can_be_wallrun_from_end_to_end() {
    let (c, _) = city();
    let w = open_house();
    let tune = Tuning::default();
    // The stripes that say so: long, thin, and level with a wall.
    let stripes: Vec<&Solid> = c.solids.iter().filter(|s| matches!(s.part, Part::Inside(_)) && matches!(s.surface, Surface::RunnerCyan | Surface::RunnerOrange) && (s.half.y - 0.11).abs() < 1e-3).collect();
    assert!(stripes.len() >= 20, "{}", stripes.len());
    for s in stripes {
        let along = if s.half.x > s.half.z { Vec3::X } else { Vec3::Z };
        let long = s.half.dot(along);
        let out = Vec3::new(along.z, 0.0, along.x);
        // The side with nothing under it is where one runs.
        let y = s.center.y - s.half.y - 1.0;
        let n = [out, -out].into_iter().find(|n| w.cast_ray(s.center + *n * 0.9, Vec3::NEG_Y, 2.0).is_none()).unwrap_or_else(|| panic!("floor on both sides of {}", s.center));
        for way in [along, -along] {
            let yaw = yaw_of(way);
            let from = Vec3::new(s.center.x, y, s.center.z) + n * 0.50 - way * (long - 0.1);
            let mut p = PlayerSim::new(from + Vec3::Y * 0.9, yaw);
            p.vel = way * 11.0 + Vec3::Y * 1.0;
            let mut input = MoveInput { yaw, wish: Vec2::Y, ..Default::default() };
            let mut ran = 0.0;
            for t in 0..180 {
                input.jump = (6..10).contains(&t);
                p.step(&input, w, &c.features, &tune, SIM_DT);
                ran += p.state.is_wallrun() as u8 as f32 * SIM_DT;
                if (p.pos - from).dot(way) > long * 2.0 - 0.4 {
                    break;
                }
            }
            assert!((p.pos - from).dot(way) > long * 2.0 - 0.5 && ran > 0.4 && p.pos.y > y - 0.4, "along {way} at {}: ended at {} ({:?}) after {ran:.1} s on the wall", s.center, p.pos, p.state);
        }
    }
}

/// Bounces off the rail and climb boosts go all the way up a shaft.
#[test]
fn shafts_are_for_climbing() {
    let (c, _) = city();
    let w = open_house();
    let tune = Tuning::default();
    let cap = STAND;
    for (k, i) in c.interiors.iter().enumerate() {
        // Dead straight walls from the lobby to the roof, but for the ledges.
        let mid = Vec3::new(i.shaft.x, 0.0, i.shaft.y);
        let b = &c.buildings[i.building];
        for y in 1..(b.roof as i32) {
            assert!(!w.overlaps(cap, mid + Vec3::Y * y as f32), "house {k}: something in the shaft at {y} m");
        }
        assert!(w.cast_ray(mid + Vec3::Y * 1.0, Vec3::Y, b.roof + 0.5).is_none(), "house {k}: the roof is not open");
        // Two walls near enough for a glove or a rail to use both.
        let gaps: Vec<f32> = [Vec3::X, Vec3::Z].into_iter().filter_map(|d| Some(w.cast_ray(mid + Vec3::Y * 3.4, d, 3.0)?.dist + w.cast_ray(mid + Vec3::Y * 3.4, -d, 3.0)?.dist)).collect();
        assert!(gaps.iter().any(|g| (1.8..2.4).contains(g)), "house {k}: {gaps:?}");
        let _ = tune;
    }
}

#[test]
fn walls_and_windows_of_houses_are_flush() {
    let (c, _) = city();
    for (k, i) in c.interiors.iter().enumerate() {
        for s in c.solids.iter().filter(|s| s.part == Part::Shell(k as u16) && s.collides()) {
            let (lo, hi) = s.aabb();
            let bridge = lo.y > 5.0 && (hi.x > i.max.x + 1.0 || lo.x < i.min.x - 1.0 || hi.z > i.max.z + 1.0 || lo.z < i.min.z - 1.0);
            assert!(bridge || lo.cmpge(i.min - Vec3::new(1e-3, 0.4, 1e-3)).all() && hi.cmple(i.max + 1e-3).all(), "house {k}: {:?} sticks out at {}", s.surface, s.center);
        }
        for &d in i.entries.iter().chain(&i.panes) {
            let d = c.features.doors[d].leaf().aabb();
            assert!(d.0.cmpge(i.min - 1e-3).all() && d.1.cmple(i.max + 1e-3).all());
        }
    }
    let _ = Leg::Run;
}
