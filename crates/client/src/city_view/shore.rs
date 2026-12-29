//! The land around the city, out to where the air hides it. To the west there is the sea,
//! with a headland across the bay and a long bridge to it; everywhere else the city goes on
//! in ever lower houses until the hills begin. Nobody gets there, so all of it is one set of
//! plain meshes, and none of it is known to the rules.

use super::*;
use shared::city::{HALF_EXTENT, QUAY, REBORN_HALF_EXTENT, WATER};

/// Tileless noise over the ground, 0 to 1.
fn rough(p: Vec2, seed: u64) -> f32 {
    let cell = |x: i32, y: i32| Rng::new((x as i64 as u64).wrapping_mul(0x9E37_79B9) ^ (y as i64 as u64).wrapping_mul(0xC2B2_AE35) << 7 ^ seed).f();
    let (i, f) = (p.floor(), p - p.floor());
    let (x, y) = (i.x as i32, i.y as i32);
    let u = f * f * (3.0 - 2.0 * f);
    let (a, b) = (cell(x, y) + (cell(x + 1, y) - cell(x, y)) * u.x, cell(x, y + 1) + (cell(x + 1, y + 1) - cell(x, y + 1)) * u.x);
    a + (b - a) * u.y
}

fn hills(p: Vec2, wide: f32) -> f32 {
    let (mut s, mut a, mut q) = (0.0, 0.5, p / wide);
    for k in 0..5 {
        s += a * rough(q, 71 + k);
        a *= 0.5;
        q = Vec2::new(q.x * 1.6 - q.y * 1.2, q.x * 1.2 + q.y * 1.6);
    }
    s
}

fn smooth(a: f32, b: f32, v: f32) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Metres from the shore: more than nought on land.
fn inland(p: Vec2) -> f32 {
    // The coast runs along the quay, and leaves it at both ends.
    let along = (p.y.abs() - 1200.0).max(0.0);
    let bend = if p.y < 0.0 { -420.0 * smooth(0.0, 1500.0, along) + 900.0 * smooth(1800.0, 7000.0, along) } else { 520.0 * smooth(0.0, 2600.0, along) - 900.0 * smooth(3000.0, 8000.0, along) };
    let ragged = (hills(p, 900.0) - 0.48) * 520.0 * smooth(60.0, 900.0, along);
    let main = p.x - (QUAY + bend + ragged);
    // Across the bay, and two islands further out.
    let mass = |c: Vec2, r: Vec2, turn: f32| {
        let q = Vec2::from_angle(-turn).rotate(p - c) / r;
        (1.0 - q.length() + (hills(p + c, 700.0) - 0.48) * 0.9) * r.min_element()
    };
    main.max(mass(Vec2::new(-3650.0, -700.0), Vec2::new(820.0, 1900.0), 0.16)).max(mass(Vec2::new(-2900.0, 2500.0), Vec2::new(210.0, 420.0), -0.5)).max(mass(Vec2::new(-6400.0, 2700.0), Vec2::new(900.0, 1500.0), 0.9))
}

/// Height of the land, or of the bottom of the sea.
pub fn ground(p: Vec2) -> f32 {
    let s = inland(p);
    if s < 0.0 {
        return WATER + (s * 0.22).max(-9.0);
    }
    let far = p.length();
    let over_there = p.x < -1700.0;
    // Flat as far as there are streets, and then the hills.
    let rise = if over_there { smooth(120.0, 700.0, s) * 0.55 } else { smooth(2300.0, 5600.0, far) };
    let edge = WATER + (s * 0.16).min(-WATER + 0.9);
    let flat_ = if over_there { edge.min(2.4) } else { -0.30 };
    let h = hills(p, 2300.0);
    let ridge = 1.0 - (2.0 * hills(p + 900.0, 3100.0) - 0.95).abs();
    flat_ + rise * (40.0 + 420.0 * (h - 0.25).max(0.0) * (0.45 + 0.75 * ridge))
}

/// Everything out there, by look.
pub fn build(seed: u64, mode: shared::GameMode) -> BTreeMap<Look, Batch> {
    if mode == shared::GameMode::Reborn {
        return build_reborn(seed);
    }
    let mut all: BTreeMap<Look, Batch> = BTreeMap::new();
    land(&mut all);
    let mut things = Vec::new();
    let mut r = Rng::new(seed ^ 0x5EA5_1DE5);
    suburbs(&mut things, &mut r);
    across_the_bay(&mut things, &mut r);
    bridge(&mut things, Vec2::new(-1240.0, -1890.0), Vec2::new(-3090.0, -1420.0), 47.0);
    seawall(&mut things);
    afloat(&mut things, &mut r);
    let mut by = BTreeMap::new();
    for (k, s) in things.iter().enumerate() {
        emit(&mut by, s, k, if s.half.max_element() > 9.0 { Grade::Plain } else { Grade::Fine });
    }
    for ((.., look), b) in by {
        all.entry(look).or_default().append(b);
    }
    all
}

/// Endless 360° futuristic coastal megalopolis for Reborn mode:
/// - West side ONLY opens onto a gleaming azure coastal bay with a sleek cable-stayed
///   sky-viaduct bridge leading to a distant western coastal peninsula skyline.
/// - North, East, and South extend seamlessly as a continuous white-and-slate urban deck
///   out to ~8.5 km, filled with 3 concentric rings of sculpted white-concrete, cobalt
///   curtain-glass, and warm Helios-amber arcology megatowers fading into sunlit coastal mist.
fn build_reborn(seed: u64) -> BTreeMap<Look, Batch> {
    let mut all: BTreeMap<Look, Batch> = BTreeMap::new();
    let mut things = Vec::new();
    let mut r = Rng::new(seed ^ 0x61A5_5C17_9E37_79B9);
    let edge = REBORN_HALF_EXTENT + 20.0; // 1120 m playable edge
    let outer = 8500.0f32;

    // Continuous urban base slabs wrapping North, East, and South seamlessly out to 8.5 km
    // (leaving West x < -edge open to the azure coastal bay).
    let slab_y = -1.6;
    let slab_h = 1.2; // top at y = -0.40
    // East mainland spanning full Z (-outer..+outer, x: edge..outer)
    things.push(
        Solid::block(Vec3::new((edge + outer) * 0.5, slab_y, 0.0), Vec3::new((outer - edge) * 0.5 + 10.0, slab_h, outer), Surface::Sidewalk, Role::Decor)
            .tinted(0.84),
    );
    // North & South mainland strips bordering playable core (x: -edge..edge)
    for side in [-1.0f32, 1.0] {
        things.push(
            Solid::block(
                Vec3::new(0.0, slab_y, side * (edge + outer) * 0.5),
                Vec3::new(edge + 10.0, slab_h, (outer - edge) * 0.5 + 10.0),
                Surface::Sidewalk,
                Role::Decor,
            )
            .tinted(0.84),
        );
    }

    // Crisp stark-white waterfront promenade seawall along the single western bay edge.
    things.push(Solid::block(Vec3::new(-edge - 6.0, -1.2, 0.0), Vec3::new(9.0, 2.2, outer), Surface::White, Role::Decor).tinted(0.98));
    // North/South coastal continuation seawall spurs along the bay curve.
    for side in [-1.0f32, 1.0] {
        things.push(Solid::block(Vec3::new(-edge - 240.0, -1.2, side * 3800.0), Vec3::new(260.0, 2.0, 2600.0), Surface::White, Role::Decor).tinted(0.92));
    }

    // Distant western coastal peninsula across the bay (x = -2900..-4900).
    let pen_x = -3850.0f32;
    things.push(Solid::block(Vec3::new(pen_x, -1.0, 0.0), Vec3::new(980.0, 2.8, 3400.0), Surface::Sidewalk, Role::Decor).tinted(0.86));
    things.push(Solid::block(Vec3::new(pen_x + 975.0, -0.5, 0.0), Vec3::new(14.0, 2.6, 3400.0), Surface::White, Role::Decor).tinted(0.97));

    // Futuristic cable-stayed sky-viaduct bridge spanning the western bay!
    let (bx0, bx1, by, bz) = (-edge, pen_x + 970.0, 28.0, 120.0);
    let bmid = (bx0 + bx1) * 0.5;
    let blen = (bx0 - bx1).abs();
    things.push(Solid::block(Vec3::new(bmid, by, bz), Vec3::new(blen * 0.5 + 10.0, 1.3, 9.5), Surface::White, Role::Decor).tinted(0.98));
    for p_frac in [0.28f32, 0.72] {
        let px = bx1 + blen * p_frac;
        let pylon_top = by + 135.0;
        for sz in [-10.0f32, 10.0] {
            things.push(Solid::block(Vec3::new(px, pylon_top * 0.5 - 2.0, bz + sz), Vec3::new(3.8, pylon_top * 0.5 + 2.0, 2.6), Surface::White, Role::Decor).tinted(0.98));
        }
        things.push(Solid::block(Vec3::new(px, by + 95.0, bz), Vec3::new(2.8, 2.8, 12.0), Surface::White, Role::Decor).tinted(0.98));
        things.push(Solid::block(Vec3::new(px, pylon_top + 3.0, bz), Vec3::splat(1.8), Surface::NeonAmber, Role::Decor));
        // Diagonal cable stays on both sides.
        for sz in [-9.6f32, 9.6] {
            for k in 1..=6 {
                let reach = k as f32 * 52.0;
                for dir_x in [-1.0f32, 1.0] {
                    let top = Vec3::new(px, pylon_top - k as f32 * 10.0, bz + sz);
                    let bot = Vec3::new(px + dir_x * reach, by + 1.4, bz + sz);
                    let along = bot - top;
                    things.push(
                        Solid::cylinder((top + bot) * 0.5, 0.55, along.length() * 0.5, Surface::Metal, Role::Decor)
                            .rotated(Quat::from_rotation_arc(Vec3::Y, along.normalize())),
                    );
                }
            }
        }
    }

    // Distant elevated transit viaduct beams radiating North, East, and South across the megalopolis.
    for z in [-720.0f32, 640.0] {
        things.push(Solid::block(Vec3::new(3800.0, 32.0, z), Vec3::new(2680.0, 1.1, 4.5), Surface::White, Role::Decor).tinted(0.95));
    }
    for x in [-420.0f32, 480.0] {
        for side in [-1.0f32, 1.0] {
            things.push(Solid::block(Vec3::new(x, 36.0, side * 3800.0), Vec3::new(4.5, 1.1, 2680.0), Surface::White, Role::Decor).tinted(0.95));
        }
    }

    // Helper for sculpted futuristic distant arcology towers (white concrete, cobalt glass, rare warm amber crown).
    let mut push_spire = |p: Vec2, hw: f32, hd: f32, tall: f32, r: &mut Rng| {
        let style_pick = r.f();
        let (surf, tint) = if style_pick < 0.48 {
            (Surface::White, 0.92 + r.f() * 0.06)
        } else if style_pick < 0.88 {
            (Surface::FacadeGlass, 0.14 + r.f() * 0.24)
        } else {
            (Surface::FacadePanel, 0.65 + r.f() * 0.25)
        };
        // Main mass.
        things.push(Solid::block(Vec3::new(p.x, tall * 0.5 - 1.0, p.y), Vec3::new(hw, tall * 0.5 + 1.0, hd), surf, Role::Decor).tinted(tint));
        // Stepped setback crown for silhouette variety (zero neon-outline spam).
        if tall > 120.0 {
            let ch = tall * r.range(0.18, 0.34);
            let crown_surf = if surf == Surface::White { Surface::FacadeGlass } else { Surface::White };
            let crown_tint = if crown_surf == Surface::White { 0.97 } else { 0.20 };
            things.push(Solid::block(Vec3::new(p.x, tall + ch * 0.5, p.y), Vec3::new(hw * 0.62, ch * 0.5, hd * 0.62), crown_surf, Role::Decor).tinted(crown_tint));
            if tall > 210.0 && r.chance(0.42) {
                things.push(Solid::block(Vec3::new(p.x, tall + ch + 1.8, p.y), Vec3::new(hw * 0.38, 1.8, hd * 0.38), Surface::NeonAmber, Role::Decor));
            }
        }
    };

    // Three concentric 360° rings spanning out to ~7.5 km on N/E/S (skipping only the open western bay).
    // Ring 1: Near dense skyline (1.25–2.5 km) — dramatic terraced skyscrapers framing playable core.
    for _ in 0..170 {
        let ang = r.range(0.0, TAU);
        let dist = r.range(1280.0, 2550.0);
        let p = Vec2::new(ang.cos() * dist, ang.sin() * dist);
        if p.x < -edge - 30.0 && p.y.abs() < 2600.0 {
            continue;
        }
        let hw = r.range(24.0, 56.0);
        let hd = r.range(24.0, 56.0);
        let tall = r.range(58.0, 255.0);
        push_spire(p, hw, hd, tall, &mut r);
    }
    // Ring 2: Mid-distance megalopolis clusters (2.5–4.8 km) — colossal arcology silhouettes.
    for _ in 0..220 {
        let ang = r.range(0.0, TAU);
        let dist = r.range(2550.0, 4850.0);
        let p = Vec2::new(ang.cos() * dist, ang.sin() * dist);
        if p.x < -edge - 30.0 && p.x > -2920.0 && p.y.abs() < 3200.0 {
            continue;
        }
        let hw = r.range(36.0, 82.0);
        let hd = r.range(36.0, 82.0);
        let tall = r.range(72.0, 340.0);
        push_spire(p, hw, hd, tall, &mut r);
    }
    // Ring 3: Far horizon atmospheric towers (4.8–7.6 km) fading seamlessly into bright sunlit mist.
    for _ in 0..150 {
        let ang = r.range(0.0, TAU);
        let dist = r.range(4850.0, 7600.0);
        let p = Vec2::new(ang.cos() * dist, ang.sin() * dist);
        if p.x < -4800.0 && p.y.abs() < 3400.0 {
            continue;
        }
        let hw = r.range(55.0, 120.0);
        let hd = r.range(55.0, 120.0);
        let tall = r.range(90.0, 380.0);
        push_spire(p, hw, hd, tall, &mut r);
    }
    // Western peninsula skyline across the bay!
    for _ in 0..85 {
        let p = Vec2::new(r.range(-4700.0, -2960.0), r.range(-3150.0, 3150.0));
        let front = 1.0 - ((-2960.0 - p.x) / 1740.0).clamp(0.0, 1.0);
        let hw = r.range(28.0, 62.0);
        let hd = r.range(28.0, 62.0);
        let tall = r.range(55.0, 290.0) * (0.55 + 0.45 * front);
        push_spire(p, hw, hd, tall, &mut r);
    }

    let mut by = BTreeMap::new();
    for (k, s) in things.iter().enumerate() {
        emit(&mut by, s, k, Grade::Plain);
    }
    for ((.., look), b) in by {
        all.entry(look).or_default().append(b);
    }
    all
}

/// The ground itself, in rings that widen with the distance.
fn land(all: &mut BTreeMap<Look, Batch>) {
    const SIDES: usize = 300;
    let mut radii = vec![HALF_EXTENT - 12.0];
    while *radii.last().unwrap_or(&0.0) < 13_000.0 {
        let last = radii[radii.len() - 1];
        radii.push(last * 1.022 + 16.0);
    }
    // Square inside, to lie along the edge of the city; round further out.
    let at = |r: f32, k: usize| {
        let (s, c) = (k as f32 / SIDES as f32 * TAU).sin_cos();
        let square = 1.0 / c.abs().max(s.abs());
        Vec2::new(c, s) * r * square.lerp(1.0, smooth(1000.0, 3600.0, r))
    };
    let place = |p: Vec2| Vec3::new(p.x, ground(p), p.y);
    let b = all.entry(Look::Paint).or_default();
    let first = b.pos.len() as u32;
    for r in &radii {
        for k in 0..SIDES {
            let p = at(*r, k);
            let here = place(p);
            let e = (r * 0.012).max(8.0);
            let n = (place(p + Vec2::Y * e) - here).cross(place(p + Vec2::X * e) - here).normalize_or(Vec3::Y);
            let green = smooth(2100.0, 3400.0, p.length()).max((p.x < -1700.0) as u8 as f32);
            let shade = 0.75 + 0.5 * hills(p, 240.0);
            // Streets and yards, then woods and meadows, bare rock where it is steep, and
            // stones along the water.
            let woods = Vec3::new(0.050, 0.075, 0.038).lerp(Vec3::new(0.115, 0.125, 0.060), smooth(0.45, 0.62, hills(p + 77.0, 420.0)));
            let c = Vec3::new(0.150, 0.152, 0.155).lerp(woods, green) * shade;
            let c = c.lerp(Vec3::new(0.21, 0.195, 0.175) * shade, smooth(0.93, 0.80, n.y));
            let c = c.lerp(Vec3::new(0.26, 0.245, 0.215), smooth(26.0, 6.0, inland(p)) * green.max(0.4));
            b.pos.push(here.to_array());
            b.nor.push(n.to_array());
            b.tan.push([1.0, 0.0, 0.0, 1.0]);
            b.uv.push([p.x / 40.0, p.y / 40.0]);
            b.col.push([c.x, c.y, c.z, 1.0]);
        }
    }
    let n = SIDES as u32;
    for ring in 0..radii.len() as u32 - 1 {
        for k in 0..n {
            let (a, c) = (first + ring * n + k, first + ring * n + (k + 1) % n);
            b.idx.extend([a, c + n, a + n, a, c, c + n]);
        }
    }
}

/// Lower and lower houses, with a cluster of taller ones here and there.
fn suburbs(all: &mut Vec<Solid>, r: &mut Rng) {
    const EVERY: f32 = 58.0;
    let n = (4200.0 / EVERY) as i32;
    for i in -n..=n {
        for j in -n..=n {
            let mut one = Rng::new(r.next_u64() ^ ((i + 500) as u64) << 20 ^ (j + 500) as u64);
            let street = if i.rem_euclid(5) == 0 || j.rem_euclid(5) == 0 { 0.0 } else { 1.0 };
            let p = Vec2::new(i as f32, j as f32) * EVERY + Vec2::new(one.range(-7.0, 7.0), one.range(-7.0, 7.0));
            let far = p.length();
            let clear = p.x.abs().max(p.y.abs()) > HALF_EXTENT + 48.0;
            // Thinner towards the hills, and none on the steep.
            let share = 0.96 - 0.80 * smooth(1900.0, 4000.0, far);
            if street == 0.0 || !clear || p.x < -1700.0 || inland(p) < 45.0 || !one.chance(share) {
                continue;
            }
            let y = ground(p);
            if (ground(p + Vec2::splat(20.0)) - y).abs() > 9.0 {
                continue;
            }
            let center = smooth(0.55, 0.72, hills(p + 1234.0, 760.0)) * (1.0 - smooth(1500.0, 3300.0, far) * 0.5);
            let h = 6.0 + one.f() * 13.0 + center * one.f().powi(2) * 85.0 + (1.0 - smooth(950.0, 1700.0, far)) * one.f() * 26.0;
            let half = Vec3::new(one.range(9.0, 22.0), h * 0.5 + 3.0, one.range(9.0, 22.0));
            let s = *one.pick(&[Surface::FacadeConcrete, Surface::FacadeBrick, Surface::FacadePanel, Surface::FacadeBrick, Surface::FacadeConcrete, Surface::FacadeGlass]);
            all.push(Solid::block(Vec3::new(p.x, y + h * 0.5 - 3.0, p.y), half, s, Role::Decor).tinted(one.f()));
        }
    }
}

/// Lit floors, a few on every tower: from three kilometres away a window is far less than a
/// pixel, but the light of a whole storey is not.
fn lit(all: &mut Vec<Solid>, s: &Solid, share: f32, r: &mut Rng) {
    let storeys = (s.half.y * 2.0 / 7.0) as i32;
    for k in 1..storeys {
        if !r.chance(share) {
            continue;
        }
        let y = s.center.y - s.half.y + k as f32 * 7.0;
        let long = r.range(0.25, 0.85);
        let (dx, dz) = (r.range(-1.0, 1.0) * (1.0 - long), r.range(-1.0, 1.0) * (1.0 - long));
        // On the sides that look at the city.
        all.push(Solid::block(Vec3::new(s.center.x + s.half.x + 0.1, y, s.center.z + dz * s.half.z), Vec3::new(0.15, 0.8, s.half.z * long), Surface::Lamp, Role::Decor).tinted(r.range(0.0, 0.7)));
        if r.chance(0.5) {
            let side = if r.chance(0.5) { 1.0 } else { -1.0 };
            all.push(Solid::block(Vec3::new(s.center.x + dx * s.half.x, y + 3.0, s.center.z + side * (s.half.z + 0.1)), Vec3::new(s.half.x * long, 0.7, 0.15), Surface::Lamp, Role::Decor).tinted(r.range(0.0, 0.7)));
        }
    }
}

/// The other town: towers along its waterfront, standing on ground.
fn across_the_bay(all: &mut Vec<Solid>, r: &mut Rng) {
    let mut placed: Vec<(Vec2, f32)> = vec![];
    for _ in 0..1500 {
        let p = Vec2::new(r.range(-4300.0, -2700.0), r.range(-2500.0, 1100.0));
        let s = inland(p);
        let front = 1.0 - smooth(60.0, 620.0, s);
        if s < 40.0 || !r.chance(0.18 + 0.82 * front) {
            continue;
        }
        // Tallest where the bridge arrives and in the middle of the bay.
        let middle = (-((p.y + 650.0) / 520.0).powi(2)).exp();
        let h = 14.0 + r.f() * 26.0 + front * middle * r.f().powf(1.6) * 210.0;
        let half = Vec2::new(r.range(10.0, 21.0), r.range(10.0, 21.0));
        let reach = half.max_element() + 6.0;
        if placed.iter().any(|q| q.0.distance(p) < q.1 + reach) {
            continue;
        }
        placed.push((p, reach));
        // On the lowest of its corners, or a corner of it would hang over the slope.
        let low = |half: Vec2| [Vec2::NEG_ONE, Vec2::new(1.0, -1.0), Vec2::new(-1.0, 1.0), Vec2::ONE].iter().map(|c| ground(p + *c * half)).fold(f32::MAX, f32::min);
        if low(half) < WATER + 0.5 {
            placed.pop();
            continue;
        }
        let y = low(half) - 2.0;
        let face = *r.pick(&[Surface::FacadeConcrete, Surface::FacadeGlass, Surface::FacadePanel, Surface::FacadeGlass]);
        let tint = r.f();
        let tower = Solid::block(Vec3::new(p.x, y + h * 0.5, p.y), Vec3::new(half.x, h * 0.5, half.y), face, Role::Decor).tinted(tint);
        all.push(tower);
        lit(all, &tower, 0.34, r);
        if h > 90.0 {
            // Set back at the top, with a light for those who fly.
            let up = h * 0.16;
            all.push(Solid::block(Vec3::new(p.x, y + h + up * 0.5, p.y), Vec3::new(half.x * 0.62, up * 0.5, half.y * 0.62), face, Role::Decor).tinted(tint));
            all.push(Solid::cylinder(Vec3::new(p.x, y + h + up + 9.0, p.y), 0.5, 9.0, Surface::Metal, Role::Decor));
            all.push(Solid::block(Vec3::new(p.x, y + h + up + 18.6, p.y), Vec3::splat(1.1), Surface::Beacon, Role::Decor));
        }
    }
}

/// A suspension bridge with its lamps lit: deck, two pairs of towers, cables and hangers.
fn bridge(all: &mut Vec<Solid>, a: Vec2, z: Vec2, high: f32) {
    let d = z - a;
    let (long, turn) = (d.length(), Quat::from_rotation_y(f32::atan2(-d.y, d.x)));
    // So far along, so far to the side, and up.
    let at = |t: f32, side: f32, y: f32| Vec3::new(a.x, 0.0, a.y) + turn * Vec3::new(t, y, side);
    let mut put = |c: Vec3, h: Vec3, s: Surface| all.push(Solid::block(c, h, s, Role::Decor).rotated(turn));
    put(at(long * 0.5, 0.0, high), Vec3::new(long * 0.5 + 60.0, 1.7, 11.5), Surface::Concrete);
    for s in [-1.0, 1.0] {
        put(at(long * 0.5, s * 11.8, high + 1.9), Vec3::new(long * 0.5 + 60.0, 0.6, 0.35), Surface::Metal);
    }
    let (first, last, top) = (long * 0.22, long * 0.78, high + 118.0);
    for t in [first, last] {
        for s in [-1.0, 1.0] {
            put(at(t, s * 13.6, top * 0.5 - 6.0), Vec3::new(3.6, top * 0.5 + 6.0, 2.6), Surface::Concrete);
        }
        for y in [high - 6.0, high + 42.0, high + 82.0, top - 3.0] {
            put(at(t, 0.0, y), Vec3::new(2.6, 2.7, 13.0), Surface::Concrete);
        }
        put(at(t, 0.0, WATER + 1.5), Vec3::new(13.0, 4.5, 24.0), Surface::Concrete);
        put(at(t, 0.0, top + 2.0), Vec3::splat(1.3), Surface::Beacon);
    }
    let mut n = 0;
    while n as f32 * 92.0 < long {
        let t = n as f32 * 92.0;
        // Piers under the ends, where nothing hangs.
        if t < first - 40.0 || t > last + 40.0 {
            put(at(t, 0.0, high * 0.5 - 5.0), Vec3::new(2.2, high * 0.5 + 4.0, 8.0), Surface::Concrete);
        }
        n += 1;
    }
    // Height of the cable at a place: a chain between the towers, straight outside them.
    let rope = |t: f32| {
        let low = high + 7.0;
        if t < first {
            low + (top - low) * (t / first)
        } else if t > last {
            low + (top - low) * ((long - t) / (long - last))
        } else {
            let k = (t - first) / (last - first) * 2.0 - 1.0;
            low + (top - low) * k * k
        }
    };
    let pieces = 64;
    for side in [-13.6f32, 13.6] {
        for k in 0..pieces {
            let (t0, t1) = (long * k as f32 / pieces as f32, long * (k + 1) as f32 / pieces as f32);
            let (p, q) = (at(t0, side, rope(t0)), at(t1, side, rope(t1)));
            let along = q - p;
            all.push(Solid::cylinder((p + q) * 0.5, 0.85, along.length() * 0.5, Surface::Metal, Role::Decor).rotated(Quat::from_rotation_arc(Vec3::Y, along.normalize())));
            // Hangers, and a string of lights that follows the cable.
            let h = (rope(t0) - high) * 0.5;
            all.push(Solid::block(at(t0, side, high + h), Vec3::new(0.22, h, 0.22), Surface::Metal, Role::Decor));
            all.push(Solid::block(at(t0, side, rope(t0) + 1.4), Vec3::splat(0.75), Surface::Lamp, Role::Decor).tinted(0.7));
            all.push(Solid::block(at(t0, side * 0.80, high + 8.0), Vec3::new(1.0, 0.35, 1.0), Surface::Lamp, Role::Decor).tinted(0.1));
        }
    }
}

/// A wall against the sea beyond both ends of the quay, with lamps along the promenade, and
/// piers.
fn seawall(all: &mut Vec<Solid>) {
    // Where the coast crosses a line across the shore.
    let coast = |y: f32| {
        let (mut a, mut b) = (-2100.0f32, 300.0f32);
        for _ in 0..24 {
            let m = (a + b) * 0.5;
            if inland(Vec2::new(m, y)) > 0.0 { b = m } else { a = m }
        }
        Vec2::new(b + 6.0, y)
    };
    for side in [-1.0f32, 1.0] {
        let line: Vec<Vec2> = (0..70).map(|k| coast(side * (1196.0 + k as f32 * 26.0))).collect();
        for (k, w) in line.windows(2).enumerate() {
            let (p, q) = (w[0], w[1]);
            let d = q - p;
            if d.length() > 140.0 {
                continue;
            }
            let turn = Quat::from_rotation_y(f32::atan2(-d.y, d.x));
            let m = (p + q) * 0.5;
            all.push(Solid::block(Vec3::new(m.x, -2.2, m.y), Vec3::new(d.length() * 0.5 + 0.8, 3.4, 1.3), Surface::Concrete, Role::Decor).rotated(turn));
            all.push(Solid::block(Vec3::new(m.x, 1.35, m.y), Vec3::new(d.length() * 0.5 + 0.8, 0.18, 1.6), Surface::White, Role::Decor).rotated(turn));
            if k % 2 == 0 {
                let c = p + Vec2::new(9.0, 0.0);
                all.push(Solid::cylinder(Vec3::new(c.x, 3.0, c.y), 0.16, 3.6, Surface::Metal, Role::Decor));
                all.push(Solid::block(Vec3::new(c.x, 6.8, c.y), Vec3::new(0.7, 0.22, 0.7), Surface::Lamp, Role::Decor).tinted(0.1));
            }
            if k % 17 == 8 {
                // A pier out into the water.
                let c = m - Vec2::new(46.0, 0.0);
                all.push(Solid::block(Vec3::new(c.x, 0.5, c.y), Vec3::new(48.0, 0.45, 5.5), Surface::Concrete, Role::Decor));
                for i in 0..7 {
                    for s in [-4.6, 4.6] {
                        all.push(Solid::cylinder(Vec3::new(c.x - 44.0 + i as f32 * 14.5, -3.5, c.y + s), 0.55, 4.0, Surface::Concrete, Role::Decor));
                    }
                }
                all.push(Solid::block(Vec3::new(c.x - 34.0, 3.6, c.y), Vec3::new(9.0, 2.7, 4.6), Surface::FacadePanel, Role::Decor).tinted(0.6));
            }
        }
    }
}

/// Buoys of the fairway, and ships that lie at anchor or are under way.
fn afloat(all: &mut Vec<Solid>, r: &mut Rng) {
    for k in 0..9 {
        for side in [-1.0f32, 1.0] {
            let p = Vec3::new(QUAY - 210.0 - k as f32 * 170.0, WATER, -260.0 + k as f32 * 46.0 + side * 62.0);
            all.push(Solid::cylinder(p + Vec3::Y * 0.35, 1.25, 0.75, if side > 0.0 { Surface::RunnerRed } else { Surface::Cloth }, Role::Decor).tinted(0.34));
            all.push(Solid::cylinder(p + Vec3::Y * 2.3, 0.34, 1.6, if side > 0.0 { Surface::RunnerRed } else { Surface::Cloth }, Role::Decor).tinted(0.34));
            all.push(Solid::block(p + Vec3::Y * 4.15, Vec3::splat(0.32), if side > 0.0 { Surface::Beacon } else { Surface::NeonGreen }, Role::Decor));
        }
    }
    for (x, z, yaw, long) in [(-1750.0, 640.0, 0.3, 74.0), (-2250.0, -420.0, 1.2, 92.0), (-3050.0, 1650.0, -0.5, 110.0), (-1950.0, 1500.0, 2.3, 62.0), (-5200.0, 900.0, 0.1, 130.0), (-7800.0, -2600.0, 0.8, 140.0)] {
        let turn = Quat::from_rotation_y(yaw);
        let at = |f: f32, y: f32, s: f32| Vec3::new(x, WATER, z) + turn * Vec3::new(f, y, s);
        let wide = long * 0.17;
        let mut put = |c: Vec3, h: Vec3, s: Surface, tint: f32| all.push(Solid::block(c, h, s, Role::Decor).rotated(turn).tinted(tint));
        let hull = r.f();
        // The hull, narrower towards the bow in three steps, and red below.
        for (from, to, w) in [(-1.0, 0.70, 1.0), (0.70, 0.86, 0.74), (0.86, 1.0, 0.40)] {
            let (c, h) = ((from + to) * 0.5 * long, (to - from) * 0.5 * long);
            put(at(c, 4.4, 0.0), Vec3::new(h, 4.4, wide * w), Surface::Cloth, if hull > 0.5 { 0.44 } else { 0.05 });
            put(at(c, 0.4, 0.0), Vec3::new(h + 0.1, 0.8, wide * w + 0.1), Surface::Cloth, 0.56);
        }
        // What it carries, the bridge aft, and lights.
        for i in 0..5 {
            let h = 3.9 + r.below(3) as f32 * 2.59;
            put(at(long * (-0.42 + i as f32 * 0.22), 8.8 + h * 0.5, 0.0), Vec3::new(long * 0.095, h * 0.5 + 1.0, wide * 0.86), Surface::Crates, r.f());
        }
        put(at(-long * 0.78, 17.0, 0.0), Vec3::new(long * 0.085, 8.6, wide * 0.90), Surface::White, 0.5);
        for y in [14.0, 18.0, 22.6] {
            put(at(-long * 0.78, y, 0.0), Vec3::new(long * 0.086, 0.55, wide * 0.84), Surface::Lamp, 0.2);
        }
        put(at(-long * 0.80, 31.0, 0.0), Vec3::new(0.5, 6.0, 0.5), Surface::Metal, 0.5);
        put(at(-long * 0.80, 37.4, 0.0), Vec3::splat(0.6), Surface::Beacon, 0.5);
        put(at(long * 0.92, 15.0, 0.0), Vec3::new(0.35, 6.4, 0.35), Surface::Metal, 0.5);
        put(at(long * 0.92, 21.6, 0.0), Vec3::splat(0.5), Surface::Lamp, 0.9);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_far_away_floats() {
        // Where the city ends there is land on three sides and the quay on the fourth.
        for k in -8..=8 {
            let a = k as f32 * 110.0;
            for p in [Vec2::new(HALF_EXTENT + 120.0, a), Vec2::new(a, HALF_EXTENT + 120.0), Vec2::new(a, -HALF_EXTENT - 120.0)] {
                assert!((-1.0..0.0).contains(&ground(p)), "{p}: {}", ground(p));
            }
            assert!(ground(Vec2::new(QUAY - 60.0, a)) < WATER - 2.0, "no water before the quay at {a}");
        }
        let mut things = vec![];
        let mut r = Rng::new(3);
        suburbs(&mut things, &mut r);
        across_the_bay(&mut things, &mut r);
        let houses: Vec<&Solid> = things.iter().filter(|s| s.surface.is_facade() && s.half.x > 8.5).collect();
        assert!(houses.len() > 2500, "{}", houses.len());
        // Tops set back on a tower stand on that.
        let on_another = |s: &Solid| things.iter().any(|o| o.half.x > s.half.x && (o.center.x - s.center.x).abs() + (o.center.z - s.center.z).abs() < 0.1 && (o.top() - s.center.y + s.half.y).abs() < 0.1);
        for s in houses.into_iter().filter(|s| !on_another(s)) {
            let foot = s.center.y - s.half.y;
            for c in [Vec2::new(-1.0, -1.0), Vec2::new(1.0, -1.0), Vec2::new(-1.0, 1.0), Vec2::ONE] {
                let p = Vec2::new(s.center.x, s.center.z) + c * Vec2::new(s.half.x, s.half.z);
                assert!(inland(p) > 0.0 && foot < ground(p) + 0.5, "a house in the air or in the sea at {p}: foot {foot}, ground {}", ground(p));
            }
        }
    }

    #[test]
    fn the_land_is_cheap_to_draw() {
        let all = build(2026, shared::GameMode::Legacy);
        let count: usize = all.values().map(|b| b.idx.len() / 3).sum();
        println!("{} pieces, {count} triangles beyond the city", all.len());
        assert!(all.len() < 24 && count < 260_000);
    }

    #[test]
    fn reborn_horizon_is_endless_360_and_cheap_to_draw() {
        let all = build(2026, shared::GameMode::Reborn);
        let count: usize = all.values().map(|b| b.idx.len() / 3).sum();
        let (mut min_x, mut max_x, mut min_z, mut max_z) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        for b in all.values() {
            for p in &b.pos {
                min_x = min_x.min(p[0]);
                max_x = max_x.max(p[0]);
                min_z = min_z.min(p[2]);
                max_z = max_z.max(p[2]);
            }
        }
        assert!(count < 200_000, "reborn distant skyline too heavy: {count} tris");
        assert!(max_x > 4000.0 && max_z > 4000.0 && min_z < -4000.0 && min_x < -3000.0, "reborn horizon bounds too small: x=({min_x},{max_x}), z=({min_z},{max_z})");
    }
}
