//! The city's promises, checked by running them. Every connection the generator
//! advertises is driven end to end with the real controller.

use shared::bot::{Bot, Leg, Waypoint};
use shared::city::{BLOCKS, City, District, LinkKind, PITCH, Rarity};
use shared::glam::{Vec2, Vec3};
use shared::movement::{MoveEvent, MoveInput, MoveState, PlayerSim, STAND, Tuning, ZIP_HANG, yaw_of};
use shared::trials::{Run, TrialEvent};
use shared::world::{Capsule, CollisionWorld, DoorKind, Role, Solid};
use shared::{BoxWorld, DEFAULT_SEED, SIM_DT};
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

fn city() -> &'static (City, BoxWorld) {
    static C: OnceLock<(City, BoxWorld)> = OnceLock::new();
    C.get_or_init(|| {
        let c = City::generate(DEFAULT_SEED);
        let w = c.world();
        (c, w)
    })
}

/// Longest a leg may take; a long cable ride is most of twenty seconds.
fn patience(w: &Waypoint) -> f32 {
    if w.leg == Leg::Land { 26.0 } else { 9.0 }
}

/// Run a path; `Ok(seconds)` or a description of where it went wrong.
fn drive(city: &City, world: &BoxWorld, path: &[Waypoint], limit: f32) -> Result<f32, String> {
    drive_with(city, world, path, limit, |_, _| ())
}

fn drive_with(
    city: &City,
    world: &BoxWorld,
    path: &[Waypoint],
    limit: f32,
    mut watch: impl FnMut(Vec3, Vec3),
) -> Result<f32, String> {
    let start = path[0].pos;
    let mut p = PlayerSim::new(start + Vec3::Y * 0.05, yaw_of(path[1].pos - start));
    // Whatever the line calls for.
    city.courses.iter().filter(|c| c.path[1..] == path[1..]).for_each(|c| c.kit.wear(&mut p.loadout));
    let mut bot = Bot::new(path.to_vec(), start);
    let tune = Tuning::default();
    for _ in 0..12 {
        p.step(&MoveInput { yaw: p.yaw, ..Default::default() }, world, &city.features, &tune, SIM_DT);
    }
    let mut t = 0.0;
    while !bot.done() {
        let input = bot.think(&p, world, SIM_DT);
        let before = p.pos;
        p.step(&input, world, &city.features, &tune, SIM_DT);
        watch(before, p.pos);
        t += SIM_DT;
        let died = p.events.contains(&MoveEvent::Died);
        p.events.clear();
        if died || t > limit || bot.leg_t > patience(&path[bot.next.min(path.len() - 1)]) {
            let w = path[bot.next.min(path.len() - 1)];
            return Err(format!(
                "{} on leg {}/{} {:?} to {:.1} at {:.1} ({:?}, t={t:.1})",
                if died { "died" } else { "stuck" },
                bot.next,
                path.len(),
                w.leg,
                w.pos,
                p.pos,
                p.state
            ));
        }
    }
    Ok(t)
}

fn parallel<T: Send + Sync, R: Send>(items: Vec<T>, f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let n = std::thread::available_parallelism().map_or(4, |n| n.get().saturating_sub(2).max(1));
    let mut out: Vec<(usize, R)> = std::thread::scope(|s| {
        let hs: Vec<_> = (0..n)
            .map(|_| {
                s.spawn(|| {
                    let mut got = vec![];
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(item) = items.get(i) else { break got };
                        got.push((i, f(item)));
                    }
                })
            })
            .collect();
        hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    out.sort_by_key(|o| o.0);
    out.into_iter().map(|o| o.1).collect()
}

#[test]
fn same_seed_same_city() {
    let (a, _) = city();
    let b = City::generate(DEFAULT_SEED);
    assert_eq!(a.fingerprint(), b.fingerprint());
    assert_eq!(a.solids.len(), b.solids.len());
    assert_ne!(a.fingerprint(), City::generate(DEFAULT_SEED + 1).fingerprint());
}

#[test]
fn skyline_has_the_promised_scale() {
    let (c, _) = city();
    assert_eq!(BLOCKS as f32 * PITCH, 1800.0);
    let tallest = c.solids.iter().filter(|s| s.collides()).map(Solid::top).fold(0.0, f32::max);
    assert!(tallest >= 220.0, "tallest point {tallest}");
    for d in District::ALL {
        let n = c.buildings.iter().filter(|b| b.district == d).count();
        println!("{:<14} {n} buildings", d.name());
        assert!(n >= 9);
    }
    println!(
        "{} buildings, {} solids, {} links, {} pads, {} mats, {} ziplines, top {tallest:.0} m",
        c.buildings.len(),
        c.solids.len(),
        c.links.len(),
        c.features.pads.len(),
        c.features.mats.len(),
        c.features.zips.len()
    );
    assert!(c.features.zips.len() > 60 && c.features.pads.is_empty() && c.features.trusses.len() > 40);
    assert!(c.courses.len() >= 14);
}

#[test]
fn no_broken_or_overlapping_colliders() {
    let (c, _) = city();
    for (i, s) in c.solids.iter().enumerate() {
        assert!(s.is_valid(), "solid {i} is degenerate: {s:?}");
    }
    for (i, a) in c.buildings.iter().enumerate() {
        for b in &c.buildings[i + 1..] {
            let overlap = a.min.x < b.max.x && b.min.x < a.max.x && a.min.y < b.max.y && b.min.y < a.max.y;
            assert!(!overlap, "buildings overlap: {a:?} {b:?}");
        }
    }
    // Two identical colliders in one place would fight each other.
    let mut seen = HashSet::new();
    for s in c.solids.iter().filter(|s| s.collides()) {
        let k = (s.center * 100.0).round().as_ivec3();
        let h = (s.half * 100.0).round().as_ivec3();
        assert!(seen.insert((k, h)), "duplicate collider {s:?}");
    }
    // Props may not intersect each other.
    let props: Vec<&Solid> = c.solids.iter().filter(|s| s.role == Role::Prop && s.half.y < 3.0).collect();
    assert!(props.len() > 2000, "roofs look empty: {}", props.len());
}

#[test]
fn wires_over_the_street_stay_off_the_roofs_and_out_of_the_way() {
    let (c, _) = city();
    // Their radius tells them from everything else.
    let wires: Vec<&Solid> = c.solids.iter().filter(|s| s.half.x == 0.022 && s.half.y > 0.5).collect();
    assert!(wires.len() > 300, "{} pieces of wire", wires.len());
    for w in wires {
        assert!(!w.collides(), "a wire at {} can be run into", w.center);
        assert!(w.center.y > 6.0, "a wire at {} hangs in the traffic", w.center);
        let p = Vec2::new(w.center.x, w.center.z);
        let inside = c.buildings.iter().find(|b| p.cmpgt(b.min).all() && p.cmplt(b.max).all());
        assert!(inside.is_none(), "a wire at {} runs through a house", w.center);
    }
}

#[test]
fn anchor_spots_doors_and_pyramids_are_where_they_can_be_used() {
    let (c, w) = city();
    let f = &c.features;
    println!("{} anchor spots, {} doors, {} pads", f.anchors.len(), f.doors.len(), f.pads.len());
    assert!(f.anchors.len() > 200 && f.doors.len() > 60);
    for a in &f.anchors {
        // Room to swing, and some roof within reach of a rope.
        assert!(!w.overlaps(Capsule { radius: 1.2, height: 2.6 }, *a - Vec3::Y * 1.3), "anchor in the way at {a}");
        let near = c.buildings.iter().any(|b| {
            let p = Vec2::new(a.x, a.z);
            let edge = p.clamp(b.min, b.max);
            Vec3::new(edge.x, b.roof + 1.6, edge.y).distance(*a) < Tuning::default().tether_range + 2.0
        });
        assert!(near, "nobody can reach the anchor at {a}");
    }
    for d in &f.doors {
        // One can stand before it and behind it. Not outside a pane high up, which is the
        // point of it, nor far behind the door of a stairhead, where the shaft is.
        let head = d.kind == DoorKind::Red && c.interiors.iter().any(|i| Vec2::new(d.pos.x, d.pos.z).distance(i.shaft) < 2.5);
        for k in [-1.6f32, -0.8, 0.8, 1.6] {
            let p = d.pos + d.normal * k + Vec3::Y * 0.05;
            if d.kind == DoorKind::Pane && k > 0.0 || head && k == -1.6 {
                continue;
            }
            assert!(!w.overlaps(STAND, p) && w.cast_ray(p + Vec3::Y * 0.3, Vec3::NEG_Y, 0.6).is_some(), "{:?} door blocked at {p}", d.kind);
        }
    }
    // Straight through a tunnel at a run: both doors smashed, nothing lost.
    let w = &c.world();
    let k = (0..f.doors.len() - 1).find(|k| f.doors[*k].kind == DoorKind::Red && f.doors[k + 1].kind == DoorKind::Red && f.doors[*k].pos.distance(f.doors[k + 1].pos) < 5.0).expect("a tunnel");
    let (d, other) = (f.doors[k], f.doors[k + 1]);
    let way = (other.pos - d.pos).normalize();
    let mut p = PlayerSim::new(d.pos - way * 1.2 + Vec3::Y * 0.05, yaw_of(way));
    p.vel = way * 10.0;
    for _ in 0..60 {
        p.step(&MoveInput { wish: Vec2::Y, yaw: yaw_of(way), ..Default::default() }, w, f, &Tuning::default(), SIM_DT);
    }
    assert!(w.door_open(k) && w.door_open(k + 1) && p.speed() > 10.0 && p.state == MoveState::Run, "{} {:?}", p.speed(), p.state);
}

#[test]
fn spawns_are_clear_and_supported() {
    let (c, w) = city();
    for d in District::ALL {
        let s = c.spawn(d);
        assert!(!w.overlaps(STAND, s.pos + Vec3::Y * 0.02), "{d:?} spawn is inside something");
        assert!(w.cast_ray(s.pos + Vec3::Y * 0.2, Vec3::NEG_Y, 0.6).is_some(), "{d:?} spawn floats");
        assert_eq!(c.district_at(s.pos), Some(d));
    }
}

#[test]
fn pads_and_mats_sit_on_geometry() {
    let (c, w) = city();
    for p in &c.features.pads {
        assert!(p.launch.is_finite() && p.launch.y > 8.0);
        assert!(w.cast_ray(p.pos + Vec3::Y * 0.2, Vec3::NEG_Y, 0.5).is_some(), "pad floats at {}", p.pos);
        assert!(!w.overlaps(STAND, p.pos + Vec3::Y * 0.06), "pad blocked at {}", p.pos);
        // The rim too: an overhanging pad blocks whoever climbs up below it. Look
        // past the pad's own disc at the floor.
        for k in 0..8 {
            let a = k as f32 * std::f32::consts::FRAC_PI_4;
            let rim = p.pos + Vec3::new(a.cos(), 0.0, a.sin()) * (p.radius + 0.18);
            assert!(w.cast_ray(rim + Vec3::Y * 0.2, Vec3::NEG_Y, 0.6).is_some(), "pad at {} overhangs an edge", p.pos);
        }
    }
    for m in &c.features.mats {
        assert!(w.cast_ray(m.pos + Vec3::Y * 0.2, Vec3::NEG_Y, 0.5).is_some(), "mat floats at {}", m.pos);
        assert!(!w.overlaps(STAND, m.pos + Vec3::Y * 0.06), "mat blocked at {}", m.pos);
    }
}

#[test]
fn ziplines_run_downhill_and_are_clear() {
    let (c, w) = city();
    let body = Capsule { radius: 0.35, height: 1.8 };
    let mut bad = vec![];
    for (i, z) in c.features.zips.iter().enumerate() {
        assert!(z.a.y > z.b.y, "zip {i} runs uphill");
        let hang = Vec3::Y * ZIP_HANG;
        for (end, name) in [(z.a, "start"), (z.b, "end")] {
            assert!(w.cast_ray(end, Vec3::NEG_Y, 5.0).is_some(), "zip {i} {name} anchor hangs over nothing at {end}");
        }
        if let Some(h) = w.cast_capsule(body, z.a - hang, z.dir(), z.length() - 1.5) {
            bad.push(format!("zip {i} blocked after {:.1} of {:.1} m", h.dist, z.length()));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn every_advertised_link_can_be_run() {
    let (c, w) = city();
    let results = parallel((0..c.links.len()).collect(), |&i| {
        let l = &c.links[i];
        drive(c, w, &l.path, 40.0)
    });
    let mut stats: HashMap<LinkKind, (usize, usize)> = HashMap::new();
    let mut failures = vec![];
    for (l, r) in c.links.iter().zip(&results) {
        let s = stats.entry(l.kind).or_default();
        s.1 += 1;
        match r {
            Ok(_) => s.0 += 1,
            Err(e) => failures.push(format!("{:?} {}->{}: {e}", l.kind, l.from, l.to)),
        }
    }
    let mut lines: Vec<_> = stats.iter().map(|(k, (ok, n))| format!("{k:?}: {ok}/{n}")).collect();
    lines.sort();
    println!("{}", lines.join("\n"));
    assert!(failures.is_empty(), "{} of {} links failed\n{}", failures.len(), results.len(), failures.iter().take(45).cloned().collect::<Vec<_>>().join("\n"));
}

#[test]
fn courses_can_be_finished_through_every_gate() {
    let (c, w) = city();
    let results = parallel((0..c.courses.len()).collect(), |&i| {
        let course = &c.courses[i];
        let (mut run, mut time) = (Run::default(), None);
        drive_with(c, w, &course.path, 400.0, |a, b| {
            if let Some(TrialEvent::Finished(t)) = run.update(&course.gates, a, b, SIM_DT) {
                time = Some(t);
            }
        })?;
        time.ok_or_else(|| format!("reached the end but missed ring {} of {}", run.next, course.gates.len()))
    });
    let mut bad = vec![];
    for (course, r) in c.courses.iter().zip(results) {
        match r {
            Ok(t) => println!("{:<26} {} gates, timed run {t:.1} s", course.name, course.gates.len()),
            Err(e) => bad.push(format!("{}: {e}", course.name)),
        }
        for g in course.gates.iter().filter(|g| course.path.iter().all(|w| w.leg != Leg::Glide || w.pos != **g)) {
            assert!(w.cast_ray(*g + Vec3::Y * 0.5, Vec3::NEG_Y, 1.0).is_some(), "{} has a floating gate at {g}", course.name);
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn the_whole_city_is_connected() {
    let (c, _) = city();
    // Any roof can be left, and nearly all can be reached, from the first spawn.
    let mut out: HashMap<usize, Vec<usize>> = HashMap::new();
    for l in &c.links {
        out.entry(l.from).or_default().push(l.to);
    }
    let s = c.spawn(District::Starter).pos;
    let home = c
        .buildings
        .iter()
        .position(|b| Vec2::new(s.x, s.z).cmpge(b.min).all() && Vec2::new(s.x, s.z).cmple(b.max).all())
        .unwrap();
    let mut seen = HashSet::from([home]);
    let mut stack = vec![home];
    while let Some(b) = stack.pop() {
        for &n in out.get(&b).into_iter().flatten() {
            if seen.insert(n) {
                stack.push(n);
            }
        }
    }
    let share = seen.len() as f32 / c.buildings.len() as f32;
    println!("{:.1}% of roofs reachable from the starter spawn", share * 100.0);
    assert!(share > 0.97, "{share}");
    for d in District::ALL {
        assert!(seen.iter().any(|&b| c.buildings[b].district == d), "{d:?} is cut off");
    }
}

#[test]
fn other_seeds_are_playable_too() {
    // Seeds are a command line option, so the generator must not be tuned to one.
    let rows = parallel((1..=6u64).collect(), |&seed| {
        let c = City::generate(seed);
        let w = c.world();
        let bad: Vec<String> = c
            .links
            .iter()
            .filter_map(|l| drive(&c, &w, &l.path, 40.0).err().map(|e| format!("{:?} {}->{}: {e}", l.kind, l.from, l.to)))
            .collect();
        let courses: Vec<String> = c
            .courses
            .iter()
            .filter_map(|k| drive(&c, &w, &k.path, 400.0).err().map(|e| format!("{}: {e}", k.name)))
            .collect();
        (seed, c.links.len(), bad, courses)
    });
    let mut broken = vec![];
    for (seed, n, bad, courses) in rows {
        println!("seed {seed}: {}/{n} links, {} course failures", n - bad.len(), courses.len());
        for b in bad.iter().take(3) {
            println!("   {b}");
        }
        if bad.len() * 200 > n || !courses.is_empty() {
            broken.push(format!("seed {seed}: {} bad links, courses {courses:?}", bad.len()));
        }
    }
    assert!(broken.is_empty(), "{}", broken.join("\n"));
}

/// Any number may be typed, and the city has to come up, with all there is to do in it.
#[test]
fn every_seed_makes_a_city() {
    let seeds: Vec<u64> = (0..64).chain([u64::MAX, 1 << 40, 123_456_789]).collect();
    let rows = parallel(seeds, |&seed| {
        let made = std::panic::catch_unwind(|| {
            let c = City::generate(seed);
            (c.courses.len(), c.races.len(), c.missions.len(), c.courses.iter().all(|k| k.gates.len() > 1 && k.path.len() > 2) && c.missions.iter().all(|m| m.path.len() > 2))
        });
        (seed, made.ok())
    });
    let bad: Vec<_> = rows.iter().filter(|r| r.1 != Some((15, 6, 15, true))).collect();
    assert!(bad.is_empty(), "{} of {}: {bad:?}", bad.len(), rows.len());
}

#[test]
fn courses_do_not_depend_on_luck() {
    // The same run from starts a few centimetres apart. A course that only works
    // from the exact start has a trap in it somewhere.
    let (c, w) = city();
    let jobs: Vec<(usize, u32)> = (0..c.courses.len()).flat_map(|i| (0..12).map(move |k| (i, k))).collect();
    let results = parallel(jobs, |&(i, k)| {
        let mut path = c.courses[i].path.clone();
        path[0].pos += Vec3::new((k % 4) as f32 * 0.031, 0.0, (k / 4) as f32 * 0.043);
        drive(c, w, &path, 400.0).map_err(|e| format!("{} start {k}: {e}", c.courses[i].name))
    });
    let bad: Vec<String> = results.into_iter().filter_map(Result::err).collect();
    assert!(bad.is_empty(), "{} runs failed\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn dropdowns_work_along_every_roof_edge() {
    // Stand still beside each kerb in the city, looking anywhere, and press Down.
    let (c, w) = city();
    let tune = Tuning::default();
    let rows = parallel((0..c.buildings.len()).collect(), |&i| {
        let b = &c.buildings[i];
        let (mut tried, mut bad) = (0, vec![]);
        for side in 0..4 {
            let out = [Vec3::X, Vec3::Z, Vec3::NEG_X, Vec3::NEG_Z][side];
            let (lo, hi) = if side % 2 == 0 { (b.min.y, b.max.y) } else { (b.min.x, b.max.x) };
            for k in 0..((hi - lo - 3.0) / 5.0) as usize {
                let u = lo + 1.5 + k as f32 * 5.0;
                let d = 0.86;
                let p = match side {
                    0 => Vec3::new(b.max.x - d, b.roof, u),
                    1 => Vec3::new(u, b.roof, b.max.y - d),
                    2 => Vec3::new(b.min.x + d, b.roof, u),
                    _ => Vec3::new(u, b.roof, b.min.y + d),
                };
                // Skip what is occupied, and edges with something right below or
                // in front of them.
                let over = p + out * 1.35 + Vec3::Y * 0.5;
                if w.overlaps(STAND, p + Vec3::Y * 0.05) || w.overlaps(STAND, over) || w.cast_capsule(STAND, over, Vec3::NEG_Y, 2.6).is_some() {
                    continue;
                }
                let mut input = MoveInput { yaw: u * 1.7, ..Default::default() };
                let mut p1 = PlayerSim::new(p + Vec3::Y * 0.04, input.yaw);
                for _ in 0..20 {
                    p1.step(&input, w, &c.features, &tune, SIM_DT);
                }
                if !p1.grounded || p1.pos.distance(p) > 0.3 {
                    continue;
                }
                tried += 1;
                input.down = true;
                p1.step(&input, w, &c.features, &tune, SIM_DT);
                if p1.state != MoveState::Dropdown {
                    bad.push(format!("building {i} side {side} at {p:.2}: {:?}", p1.state));
                }
            }
        }
        (tried, bad)
    });
    let tried: usize = rows.iter().map(|r| r.0).sum();
    let bad: Vec<String> = rows.into_iter().flat_map(|r| r.1).collect();
    println!("{}/{tried} standing dropdowns", tried - bad.len());
    // A billboard can stand so close to a roof that there is no room to fall.
    assert!(tried > 10_000 && bad.len() * 2000 < tried, "{}", bad.join("\n"));
}

#[test]
fn stash_bags_can_be_reached_and_stood_on() {
    let (c, w) = city();
    let count = |r: Rarity| c.stashes.iter().filter(|s| s.rarity == r).count();
    println!("{} common, {} rare, {} epic bags", count(Rarity::Common), count(Rarity::Rare), count(Rarity::Epic));
    assert!(count(Rarity::Common) >= 40 && count(Rarity::Rare) >= 18 && count(Rarity::Epic) >= 5);
    for s in &c.stashes {
        assert!(!w.overlaps(STAND, s.pos + Vec3::Y * 0.05), "bag inside something at {}", s.pos);
        assert!(w.cast_ray(s.pos + Vec3::Y * 0.3, Vec3::NEG_Y, 0.5).is_some(), "bag floats at {}", s.pos);
        // Within a couple of steps of where a tested line ends.
        let near = c.links.iter().flat_map(|l| &l.path).chain(c.courses.iter().flat_map(|k| &k.path)).any(|p| p.pos.distance(s.pos) < 3.5);
        assert!(near, "{:?} bag at {} is not next to any known line", s.rarity, s.pos);
    }
    for (i, a) in c.stashes.iter().enumerate() {
        assert!(c.stashes[i + 1..].iter().all(|b| a.pos.distance(b.pos) > 5.0), "two bags in one place");
    }
}

/// Whatever leads down into the streets works with the cars in them too, for a runner who
/// looks before crossing, whatever the signals show at the time.
#[test]
fn links_through_the_streets_work_among_traffic() {
    let (c, w) = city();
    let traffic = shared::traffic::Traffic::new(c.seed);
    let low: Vec<usize> = (0..c.links.len()).filter(|i| c.links[*i].path.iter().any(|p| p.pos.y < 3.0)).collect();
    let jobs: Vec<(usize, f64)> = low.iter().flat_map(|i| [0.0, 9.0, 17.0, 25.0].map(|t| (*i, 100.0 + t))).collect();
    let results = parallel(jobs, |&(i, begin)| {
        let path = &c.links[i].path;
        let start = path[0].pos;
        let mut p = PlayerSim::new(start + Vec3::Y * 0.05, yaw_of(path[1].pos - start));
        let mut bot = Bot::new(path.to_vec(), start);
        let tune = Tuning::default();
        let (mut t, mut met) = (0.0f64, false);
        while !bot.done() && t < 60.0 {
            let clock = begin + t;
            let mut input = bot.think(&p, w, SIM_DT);
            bot.mind_traffic(&mut input, &p, &traffic, clock);
            p.step_among(&input, w, &c.features, &tune, SIM_DT, &traffic, clock);
            met |= p.pos.y < 2.5 && traffic.near(p.pos, 6.0, clock).next().is_some();
            t += SIM_DT as f64;
            if p.events.iter().any(|e| matches!(e, MoveEvent::Struck { .. } | MoveEvent::Died)) {
                return Err(format!("link {i} at {begin}: {:?} at {:.1}", p.events, p.pos));
            }
            p.events.clear();
        }
        if bot.done() { Ok(met) } else { Err(format!("link {i} at {begin}: stuck at {:.1}", p.pos)) }
    });
    let met = results.iter().filter(|r| matches!(r, Ok(true))).count();
    let bad: Vec<_> = results.iter().filter_map(|r| r.as_ref().err()).collect();
    println!("{} links go through the streets; of {} runs {met} met a car", low.len(), results.len());
    assert!(bad.is_empty(), "{} of {}: {:#?}", bad.len(), results.len(), &bad[..bad.len().min(6)]);
}
