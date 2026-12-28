//! The city's vehicles, sculpted from a few cross-sections each: sedans and taxis, sport
//! coupes, hatchbacks, box vans and buses. Our own shapes, after no maker's.
//!
//! All face -Z, stand on y = 0 and are in metres.

use crate::sculpt::{joined, mirrored, skin, sweep};
use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology, VertexAttributeValues};
use bevy::prelude::*;
use std::collections::BTreeMap;
use std::f32::consts::TAU;

use shared::traffic::Model;

/// A vehicle taken apart by what it is made of.
pub struct Parts {
    /// Painted body, in the colour of the material.
    pub paint: Mesh,
    pub glass: Mesh,
    /// Tyres' arches, grille, sills, plates, trims: colours in the vertices.
    pub trim: Mesh,
    /// One axle with its two wheels, at the origin, turning about X.
    pub axle: Mesh,
    /// Where the axles are: height is their radius.
    pub axles: Vec<Vec3>,
    pub front_lamps: Mesh,
    pub back_lamps: Mesh,
    /// Everything but the lamps as one, for further away; then the same with ever fewer
    /// corners, see [`REACH`].
    pub far: [Mesh; 3],
}

/// Metres up to which the first two of [`Parts::far`] are used. A pixel is as wide as a
/// hand at the first, and as a forearm at the second.
pub const REACH: [f32; 2] = [145.0, 270.0];
/// How coarse the other two are, metres.
const CELL: [f32; 2] = [0.13, 0.30];

const TYRE: [f32; 3] = [0.018, 0.018, 0.020];
const DARK: [f32; 3] = [0.030, 0.031, 0.034];
const RIM: [f32; 3] = [0.52, 0.53, 0.55];
const CHROME: [f32; 3] = [0.62, 0.63, 0.65];

/// The same mesh with one colour all over.
fn dyed(m: Mesh, c: [f32; 3]) -> Mesh {
    let n = m.count_vertices();
    m.with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[c[0], c[1], c[2], 1.0]; n])
}

fn volume(m: &Mesh) -> f32 {
    let Some(VertexAttributeValues::Float32x3(p)) = m.attribute(Mesh::ATTRIBUTE_POSITION) else { return 0.0 };
    let i: Vec<usize> = m.indices().map(|i| i.iter().collect()).unwrap_or_default();
    i.chunks(3).map(|t| Vec3::from(p[t[0]]).dot(Vec3::from(p[t[1]]).cross(Vec3::from(p[t[2]]))) / 6.0).sum()
}

/// The same with fewer corners: all that lie in one small cube become one in their middle,
/// and what has no area left goes. What touched before still does.
fn thinned(m: &Mesh, cell: f32) -> Mesh {
    let (Some(VertexAttributeValues::Float32x3(pos)), Some(VertexAttributeValues::Float32x3(nor)), Some(VertexAttributeValues::Float32x4(col))) = (m.attribute(Mesh::ATTRIBUTE_POSITION), m.attribute(Mesh::ATTRIBUTE_NORMAL), m.attribute(Mesh::ATTRIBUTE_COLOR)) else { return m.clone() };
    let idx: Vec<usize> = m.indices().map(|i| i.iter().collect()).unwrap_or_default();
    // Cubes lie evenly on both sides of the middle, so that both sides end up alike.
    let cube = |p: &[f32; 3]| p.map(|v| (v / cell).round() as i32);
    let mut cubes: BTreeMap<[i32; 3], (Vec3, f32)> = BTreeMap::new();
    for p in pos {
        let c = cubes.entry(cube(p)).or_default();
        *c = (c.0 + Vec3::from(*p), c.1 + 1.0);
    }
    // Which way a corner looks and its colour stay apart: edges stay sharp, windows dark.
    type Corner = ([i32; 3], [i32; 3], [i32; 3]);
    let corner = |i: usize| -> Corner { (cube(&pos[i]), nor[i].map(|v| (v * 1.45).round() as i32), [0, 1, 2].map(|k| (col[i][k] * 6.0).round() as i32)) };
    let mut corners: BTreeMap<Corner, (u32, Vec3, Vec3, f32)> = BTreeMap::new();
    let mut faces: BTreeMap<[[i32; 3]; 3], (f32, [Corner; 3])> = BTreeMap::new();
    for t in idx.as_chunks::<3>().0 {
        let c = [corner(t[0]), corner(t[1]), corner(t[2])];
        if c[0].0 == c[1].0 || c[1].0 == c[2].0 || c[2].0 == c[0].0 {
            continue;
        }
        let p = [0, 1, 2].map(|k| Vec3::from(pos[t[k]]));
        let area = (p[1] - p[0]).cross(p[2] - p[0]).length();
        // Of several in the same place the largest shows.
        let first = (0..3).min_by_key(|k| c[*k].0).unwrap_or(0);
        let turned = [first, (first + 1) % 3, (first + 2) % 3].map(|k| c[k]);
        let f = faces.entry(turned.map(|c| c.0)).or_insert((-1.0, turned));
        if area > f.0 {
            *f = (area, turned);
        }
    }
    for i in idx {
        let c = corners.entry(corner(i)).or_insert((u32::MAX, Vec3::ZERO, Vec3::ZERO, 0.0));
        (c.1, c.2, c.3) = (c.1 + Vec3::from(nor[i]), c.2 + Vec3::new(col[i][0], col[i][1], col[i][2]), c.3 + 1.0);
    }
    let (mut p, mut n, mut k, mut out) = (vec![], vec![], vec![], vec![]);
    for (_, face) in faces.into_values() {
        for c in face {
            let Some(v) = corners.get_mut(&c) else { continue };
            if v.0 == u32::MAX {
                v.0 = p.len() as u32;
                let (sum, count) = cubes[&c.0];
                p.push((sum / count).to_array());
                n.push(v.1.normalize_or(Vec3::Y).to_array());
                k.push((v.2 / v.3).extend(1.0).to_array());
            }
            out.push(v.0);
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD).with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, p).with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, n).with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, k).with_inserted_indices(Indices::U32(out))
}

/// Skin over cross-sections from front to back, whichever way round they were given.
fn hull(rows: Vec<Vec<Vec3>>) -> Mesh {
    let m = skin(&rows, true);
    if volume(&m) > 0.0 { m } else { skin(&rows, false) }
}

/// A cross-section across the car: half of it as (x, y) from the bottom to the top, the
/// other half its mirror image.
fn across(z: f32, half: &[(f32, f32)]) -> Vec<Vec3> {
    let mut row: Vec<Vec3> = half.iter().map(|(x, y)| Vec3::new(*x, *y, z)).collect();
    row.extend(half.iter().rev().filter(|(x, _)| *x > 1e-4).map(|(x, y)| Vec3::new(-x, *y, z)));
    row.push(row[0]);
    row
}

/// One station of a body: where, half width, underside, upper edge.
type Station = (f32, f32, f32, f32);

/// Blend more stations in, so that a handful draws a curve.
fn smooth(st: &[Station], fine: usize) -> Vec<Station> {
    let at = |i: isize| Vec4::from(st[i.clamp(0, st.len() as isize - 1) as usize]);
    let mut out = Vec::new();
    for i in 0..st.len() as isize - 1 {
        let (a, b, c, d) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        for k in 0..fine {
            let t = k as f32 / fine as f32;
            let v = 0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t + (3.0 * b - a - 3.0 * c + d) * t * t * t);
            out.push(v.into());
        }
    }
    out.push(st[st.len() - 1]);
    out
}

/// The painted lower body: sills tucked in, a crease along the doors, a shoulder, and a
/// gently domed top.
fn body(st: &[Station]) -> Mesh {
    hull(
        smooth(st, 3)
            .iter()
            .map(|&(z, w, low, top)| {
                let h = top - low;
                across(
                    z,
                    &[
                        (0.0, low),
                        (w * 0.82, low),
                        (w * 0.95, low + h * 0.10),
                        (w * 0.985, low + h * 0.34),
                        (w * 0.975, low + h * 0.52),
                        (w, low + h * 0.60),
                        (w * 0.985, low + h * 0.80),
                        (w * 0.945, low + h * 0.93),
                        (w * 0.86, top),
                        (w * 0.45, top + h * 0.035),
                        (0.0, top + h * 0.045),
                    ],
                )
            })
            .collect(),
    )
}

/// The house on top of it: `low` is the waistline, narrower at the roof by `lean`.
fn cabin(st: &[Station], lean: f32) -> Mesh {
    hull(
        smooth(st, 3)
            .iter()
            .map(|&(z, w, low, top)| {
                let h = (top - low).max(0.004);
                let t = w - lean * h;
                across(z, &[(0.0, low - 0.05), (w, low - 0.05), (w - lean * h * 0.5, low + h * 0.5), (t, low + h * 0.86), (t * 0.90, low + h * 0.97), (t * 0.5, low + h * 1.01), (0.0, low + h * 1.02)])
            })
            .collect(),
    )
}

/// A box with its edges taken off.
fn slab(c: Vec3, h: Vec3, cut: f32) -> Mesh {
    let cut = cut.min(h.min_element() * 0.9);
    let ring = |z: f32, inset: f32| {
        let (x, y) = (h.x - inset, h.y - inset);
        let k = cut.min(x * 0.9).min(y * 0.9);
        let mut r: Vec<Vec3> = [(x - k, -y), (x, k - y), (x, y - k), (x - k, y), (k - x, y), (-x, y - k), (-x, k - y), (k - x, -y)].map(|(a, b)| c + Vec3::new(a, b, z)).to_vec();
        r.push(r[0]);
        r
    };
    hull(vec![ring(-h.z, cut), ring(-h.z + cut, 0.0), ring(h.z - cut, 0.0), ring(h.z, cut)])
}

/// Something round lying across the car: (x, radius) from one end to the other.
fn turned(c: Vec3, outline: &[(f32, f32)], sides: usize) -> Mesh {
    hull(
        outline
            .iter()
            .map(|(x, r)| {
                (0..=sides)
                    .map(|k| {
                        let a = (k % sides) as f32 / sides as f32 * TAU;
                        c + Vec3::new(*x, a.sin() * r, a.cos() * r)
                    })
                    .collect()
            })
            .collect(),
    )
}

fn both(m: Mesh) -> Mesh {
    let other = mirrored(&m);
    joined([m, other])
}

/// Two wheels on an axle at the origin: tyre with a shoulder, a dished rim, spokes.
fn axle(track: f32, radius: f32, width: f32, spokes: usize) -> Mesh {
    let (w, r) = (width * 0.5, radius);
    let rim = r * 0.66;
    let tyre = turned(Vec3::X * track, &[(-w, rim * 0.6), (-w, r * 0.90), (-w * 0.70, r), (w * 0.70, r), (w, r * 0.90), (w * 0.94, rim), (w * 0.55, rim * 0.97)], 20);
    let dish = turned(Vec3::X * track, &[(-w * 0.2, rim), (w * 0.50, rim * 0.99), (w * 0.48, rim * 0.25)], 16);
    let hub = turned(Vec3::X * track, &[(w * 0.3, r * 0.17), (w * 0.86, r * 0.15), (w * 0.92, r * 0.08)], 10);
    let lip = turned(Vec3::X * track, &[(w * 0.70, rim * 1.02), (w * 0.99, rim * 1.02), (w * 0.97, rim * 0.90), (w * 0.70, rim * 0.88)], 20);
    let mut parts = vec![dyed(tyre, TYRE), dyed(dish, DARK), dyed(hub, RIM), dyed(lip, RIM)];
    for k in 0..spokes {
        let a = k as f32 / spokes as f32 * TAU;
        let out = Vec3::new(0.0, a.sin(), a.cos());
        let m = sweep(&[(Vec3::X * (track + w * 0.78) + out * r * 0.10, r * 0.085, w * 0.13), (Vec3::X * (track + w * 0.84) + out * rim * 0.55, r * 0.065, w * 0.11), (Vec3::X * (track + w * 0.80) + out * rim * 0.93, r * 0.09, w * 0.11)], out.cross(Vec3::X), 6, 3.0);
        parts.push(dyed(m, RIM));
    }
    parts.push(dyed(turned(Vec3::ZERO, &[(0.0, 0.05), (track, 0.05)], 6), DARK));
    both(joined(parts))
}

/// Dark well behind a wheel, and a lip around it, both a finger proud of the body.
fn arch(side: f32, at: Vec3, radius: f32) -> Vec<Mesh> {
    // Cut off above the road.
    let well = hull(
        [(-0.10, radius * 1.13), (0.004, radius * 1.13), (0.008, radius * 0.5)]
            .iter()
            .map(|(x, r)| {
                (0..=24)
                    .map(|k| {
                        let a = (k % 24) as f32 / 24.0 * TAU;
                        Vec3::new(side + x, (at.y + a.sin() * r).max(0.05), at.z + a.cos() * r)
                    })
                    .collect()
            })
            .collect(),
    );
    // Only over the wheel: the road side of it is open.
    let rows: Vec<(Vec3, f32, f32)> = (0..=8)
        .map(|k| {
            let a = -0.12 + k as f32 / 8.0 * (std::f32::consts::PI + 0.24);
            (Vec3::new(side + 0.004, at.y + a.sin() * radius * 1.16, at.z + a.cos() * radius * 1.16), 0.020, 0.016)
        })
        .collect();
    vec![dyed(well, [0.008, 0.008, 0.009]), dyed(sweep(&rows, Vec3::X, 6, 2.0), DARK)]
}

/// A number plate with a dark rim.
fn plate(z: f32, y: f32) -> Vec<Mesh> {
    let out = z.signum();
    vec![dyed(slab(Vec3::new(0.0, y, z), Vec3::new(0.27, 0.065, 0.012), 0.008), DARK), dyed(slab(Vec3::new(0.0, y, z + out * 0.008), Vec3::new(0.25, 0.050, 0.010), 0.006), [0.70, 0.71, 0.68])]
}

/// A lamp that follows the corner of a car: across from `x0` to `x1`, `turn` metres back
/// along the side.
fn lamp(x0: f32, x1: f32, y: f32, z: f32, turn: f32, tall: f32) -> Mesh {
    let back = -z.signum();
    both(sweep(&[(Vec3::new(x0, y, z), 0.02, tall * 0.7), (Vec3::new((x0 + x1) * 0.5, y + tall * 0.1, z + back * 0.02), 0.03, tall), (Vec3::new(x1, y + tall * 0.25, z + back * turn * 0.35), 0.03, tall), (Vec3::new(x1 + 0.035, y + tall * 0.4, z + back * turn), 0.02, tall * 0.6)], Vec3::Z, 8, 3.0))
}

/// The same on the skin of a body, wherever that is: as far out as it is `x` from the
/// middle and `y` up.
fn lamp_on(st: &[Station], front: bool, (x0, x1, y): (f32, f32, f32), tall: f32) -> Mesh {
    let mut rows = smooth(st, 3);
    if !front {
        rows.reverse();
    }
    let out = if front { -1.0 } else { 1.0 };
    let on = |x: f32| {
        let k = rows.iter().position(|(_, w, low, top)| w * 0.97 >= x && *top >= y + tall * 0.6 && *low <= y - tall).unwrap_or(rows.len() / 4);
        Vec3::new(x, y, rows[k].0 + out * 0.012)
    };
    let end = on(x1);
    let mut path: Vec<(Vec3, f32, f32)> = (0..=3).map(|k| (on(x0 + (x1 - x0) * k as f32 / 3.0), 0.022, tall * if k == 0 { 0.6 } else { 1.0 })).collect();
    // And round the corner.
    let side = |z: f32| rows.iter().min_by(|a, b| (a.0 - z).abs().total_cmp(&(b.0 - z).abs())).map_or(x1, |r| r.1);
    let z = end.z - out * 0.20;
    path.push((Vec3::new(side(z) + 0.006, y + tall * 0.2, z), 0.016, tall * 0.55));
    both(sweep(&path, Vec3::Z, 8, 3.0))
}

/// What sedans, coupes and hatchbacks have in common.
struct Shell<'a> {
    body: &'a [Station],
    cabin: &'a [Station],
    lean: f32,
    /// Along the roof: front and back end, half width, height.
    roof: (f32, f32, f32, f32),
    /// Foot of the front pillar and of the back one, as (x, y, z).
    feet: [Vec3; 2],
    axles: [f32; 2],
    radius: f32,
    wide: f32,
    spokes: usize,
    /// From and to how far out, and how high.
    front_lamp: (f32, f32, f32),
    back_lamp: (f32, f32, f32),
    /// Where doors end, and the middle pillar stands, if there is one.
    doors: &'a [f32],
    middle: Option<f32>,
}

fn car(s: &Shell) -> (Vec<Mesh>, Vec<Mesh>, Vec<Mesh>, Mesh, Vec<Vec3>, Mesh, Mesh) {
    let (z0, z1) = (s.body[0].0, s.body[s.body.len() - 1].0);
    let mut paint = vec![body(s.body)];
    let glass = vec![cabin(s.cabin, s.lean)];
    let mut trim = Vec::new();
    // Roof skin and the rails that carry it.
    let (r0, r1, rw, ry) = s.roof;
    let mid = (r0 + r1) * 0.5;
    paint.push(hull([(r0, 0.90, 0.0), (r0 + 0.10, 1.0, 0.012), (mid, 1.02, 0.030), (r1 - 0.10, 1.0, 0.012), (r1, 0.92, -0.004)].iter().map(|(z, k, up)| across(*z, &[(0.0, ry - 0.030 + up), (rw * k, ry - 0.045 + up), (rw * k + 0.018, ry - 0.022 + up), (rw * k * 0.86, ry + 0.010 + up), (0.0, ry + 0.022 + up)])).collect()));
    let rail = |from: Vec3, to: Vec3, a: f32, b: f32| both(sweep(&[(from, a, b), ((from + to) * 0.5 + Vec3::Y * 0.025, a * 0.9, b), (to, a, b)], Vec3::Z, 8, 3.0));
    paint.push(rail(s.feet[0], Vec3::new(rw + 0.005, ry - 0.030, r0 + 0.05), 0.038, 0.022));
    paint.push(rail(s.feet[1], Vec3::new(rw + 0.005, ry - 0.030, r1 - 0.05), 0.085, 0.024));
    if let Some(z) = s.middle {
        let foot = s.feet[0].x.max(s.feet[1].x) + 0.005;
        trim.push(dyed(rail(Vec3::new(foot, s.feet[0].y + 0.02, z), Vec3::new(rw + 0.012, ry - 0.045, z + 0.04), 0.045, 0.012), DARK));
    }
    // Mirrors on short arms.
    let m = s.feet[0] + Vec3::new(0.12, 0.09, 0.20);
    paint.push(both(slab(m, Vec3::new(0.095, 0.060, 0.050), 0.03)));
    trim.push(dyed(both(slab(m - Vec3::new(0.09, 0.05, 0.0), Vec3::new(0.05, 0.015, 0.025), 0.01)), DARK));
    // Gaps between doors, and their handles.
    let side = |z: f32| s.body.windows(2).find(|w| w[0].0 <= z && z <= w[1].0).map_or((s.wide, 0.25, 0.9), |w| {
        let t = (z - w[0].0) / (w[1].0 - w[0].0);
        (w[0].1 + (w[1].1 - w[0].1) * t, w[0].2 + (w[1].2 - w[0].2) * t, w[0].3 + (w[1].3 - w[0].3) * t)
    });
    for (k, z) in s.doors.iter().enumerate() {
        let (w, low, top) = side(*z);
        trim.push(dyed(both(slab(Vec3::new(w * 0.985, (low + top) * 0.5 + 0.04, *z), Vec3::new(0.010, (top - low) * 0.5 - 0.09, 0.006), 0.003)), [0.012, 0.012, 0.013]));
        if k > 0 {
            trim.push(dyed(both(slab(Vec3::new(w + 0.004, low + (top - low) * 0.74, z - 0.16), Vec3::new(0.014, 0.014, 0.085), 0.008)), CHROME));
        }
    }
    // Sills, the lower half of both bumpers, the mouth, and plates.
    let (a0, a1) = (s.axles[0] + s.radius * 1.2, s.axles[1] - s.radius * 1.2);
    trim.push(dyed(both(slab(Vec3::new(s.wide * 0.955, 0.265, (a0 + a1) * 0.5), Vec3::new(0.035, 0.055, (a1 - a0) * 0.5), 0.02)), DARK));
    let (fw, bw) = (s.body[0].1, s.body[s.body.len() - 1].1);
    trim.push(dyed(slab(Vec3::new(0.0, 0.345, z0 + 0.03), Vec3::new(fw * 0.86, 0.085, 0.075), 0.03), DARK));
    trim.push(dyed(slab(Vec3::new(0.0, 0.52, z0 + 0.015), Vec3::new(fw * 0.52, 0.045, 0.040), 0.02), [0.014, 0.014, 0.016]));
    trim.push(dyed(slab(Vec3::new(0.0, 0.36, z1 - 0.03), Vec3::new(bw * 0.88, 0.090, 0.080), 0.03), DARK));
    trim.extend(plate(z0 - 0.052, 0.44));
    trim.extend(plate(z1 + 0.012, 0.60));
    let axles: Vec<Vec3> = s.axles.iter().map(|z| Vec3::new(0.0, s.radius, *z)).collect();
    for a in &axles {
        let (w, ..) = side(a.z);
        for m in arch(w * 0.985, *a, s.radius) {
            trim.push(both(m));
        }
    }
    let wheels = axle(s.wide - 0.115, s.radius, 0.23, s.spokes);
    let front = lamp_on(s.body, true, s.front_lamp, 0.045);
    let back = lamp_on(s.body, false, s.back_lamp, 0.042);
    (paint, glass, trim, wheels, axles, front, back)
}

fn sedan(taxi: bool) -> (Vec<Mesh>, Vec<Mesh>, Vec<Mesh>, Mesh, Vec<Vec3>, Mesh, Mesh) {
    let mut all = car(&Shell {
        body: &[(-2.36, 0.70, 0.36, 0.62), (-2.26, 0.84, 0.27, 0.71), (-1.85, 0.905, 0.23, 0.79), (-1.00, 0.925, 0.22, 0.90), (0.10, 0.930, 0.22, 0.935), (1.20, 0.925, 0.22, 0.965), (1.95, 0.900, 0.25, 0.985), (2.28, 0.850, 0.31, 0.950), (2.37, 0.750, 0.40, 0.860)],
        cabin: &[(-1.08, 0.80, 0.90, 0.905), (-0.62, 0.81, 0.915, 1.175), (-0.18, 0.815, 0.925, 1.405), (0.35, 0.82, 0.935, 1.455), (0.95, 0.815, 0.95, 1.420), (1.45, 0.80, 0.965, 1.215), (1.86, 0.77, 0.98, 0.985)],
        lean: 0.33,
        roof: (-0.16, 1.02, 0.615, 1.450),
        feet: [Vec3::new(0.805, 0.925, -1.02), Vec3::new(0.795, 0.985, 1.78)],
        axles: [-1.42, 1.38],
        radius: 0.335,
        wide: 0.925,
        spokes: 5,
        front_lamp: (0.42, 0.78, 0.640),
        back_lamp: (0.34, 0.80, 0.800),
        doors: &[-0.98, 0.10, 1.02],
        middle: Some(0.12),
    });
    if taxi {
        // A light on the roof and a dark band along the doors.
        all.2.push(dyed(slab(Vec3::new(0.0, 1.535, 0.25), Vec3::new(0.30, 0.070, 0.095), 0.03), [0.95, 0.88, 0.62]));
        for k in 0..18 {
            let z = -0.86 + k as f32 * 0.10;
            all.2.push(dyed(both(slab(Vec3::new(0.926, 0.635 + if k % 2 == 0 { 0.025 } else { -0.025 }, z), Vec3::new(0.008, 0.024, 0.049), 0.002)), [0.02, 0.02, 0.022]));
        }
    }
    all
}

fn coupe() -> (Vec<Mesh>, Vec<Mesh>, Vec<Mesh>, Mesh, Vec<Vec3>, Mesh, Mesh) {
    let mut all = car(&Shell {
        body: &[(-2.21, 0.72, 0.30, 0.50), (-2.10, 0.86, 0.21, 0.595), (-1.65, 0.955, 0.17, 0.705), (-0.85, 0.945, 0.16, 0.790), (0.05, 0.930, 0.16, 0.815), (0.85, 0.955, 0.16, 0.865), (1.50, 0.975, 0.18, 0.905), (2.05, 0.920, 0.25, 0.880), (2.22, 0.820, 0.34, 0.790)],
        cabin: &[(-0.92, 0.80, 0.79, 0.795), (-0.42, 0.81, 0.805, 1.045), (0.02, 0.815, 0.815, 1.195), (0.45, 0.81, 0.84, 1.225), (1.00, 0.79, 0.87, 1.120), (1.50, 0.74, 0.895, 0.985), (1.80, 0.68, 0.90, 0.905)],
        lean: 0.44,
        roof: (0.04, 0.78, 0.610, 1.222),
        feet: [Vec3::new(0.805, 0.815, -0.86), Vec3::new(0.800, 0.900, 1.62)],
        axles: [-1.36, 1.30],
        radius: 0.345,
        wide: 0.955,
        spokes: 7,
        front_lamp: (0.46, 0.84, 0.530),
        back_lamp: (0.08, 0.86, 0.735),
        doors: &[-0.76, 0.52],
        middle: None,
    });
    // A tail that kicks up, a splitter, and two pipes.
    all.0.push(sweep(&[(Vec3::new(-0.80, 0.905, 2.02), 0.10, 0.018), (Vec3::new(0.0, 0.945, 2.10), 0.10, 0.020), (Vec3::new(0.80, 0.905, 2.02), 0.10, 0.018)], Vec3::Z, 8, 2.6));
    all.2.push(dyed(slab(Vec3::new(0.0, 0.185, -2.16), Vec3::new(0.80, 0.014, 0.12), 0.008), DARK));
    let pipe = turned(Vec3::ZERO, &[(-0.10, 0.045), (0.05, 0.050), (0.052, 0.036), (0.0, 0.032)], 12).rotated_by(Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2)).translated_by(Vec3::new(0.52, 0.30, 2.22));
    all.2.push(dyed(both(pipe), CHROME));
    all
}

fn hatch() -> (Vec<Mesh>, Vec<Mesh>, Vec<Mesh>, Mesh, Vec<Vec3>, Mesh, Mesh) {
    car(&Shell {
        body: &[(-2.05, 0.70, 0.38, 0.68), (-1.95, 0.83, 0.28, 0.780), (-1.55, 0.89, 0.24, 0.880), (-0.95, 0.905, 0.23, 0.965), (0.05, 0.910, 0.23, 1.000), (1.10, 0.905, 0.23, 1.030), (1.75, 0.885, 0.27, 1.050), (2.02, 0.835, 0.35, 1.020), (2.08, 0.760, 0.44, 0.940)],
        cabin: &[(-1.10, 0.79, 0.955, 0.960), (-0.68, 0.80, 0.975, 1.270), (-0.28, 0.805, 0.985, 1.505), (0.40, 0.81, 1.00, 1.560), (1.15, 0.805, 1.02, 1.540), (1.62, 0.79, 1.035, 1.440), (1.95, 0.76, 1.04, 1.060)],
        lean: 0.27,
        roof: (-0.26, 1.58, 0.650, 1.555),
        feet: [Vec3::new(0.795, 0.985, -1.04), Vec3::new(0.785, 1.045, 1.90)],
        axles: [-1.28, 1.26],
        radius: 0.325,
        wide: 0.905,
        spokes: 6,
        front_lamp: (0.40, 0.77, 0.710),
        back_lamp: (0.48, 0.79, 0.885),
        doors: &[-0.92, 0.12, 1.00],
        middle: Some(0.14),
    })
}

/// A delivery van: a cab with a sloped screen, and a tall box behind it.
fn van() -> (Vec<Mesh>, Vec<Mesh>, Vec<Mesh>, Mesh, Vec<Vec3>, Mesh, Mesh) {
    let r = 0.385;
    let axles = vec![Vec3::new(0.0, r, -2.15), Vec3::new(0.0, r, 1.75)];
    let cab = body(&[(-3.13, 0.80, 0.42, 0.86), (-3.02, 0.94, 0.34, 1.02), (-2.60, 0.99, 0.30, 1.19), (-2.10, 1.00, 0.30, 1.27), (-1.40, 1.00, 0.30, 1.28), (-1.12, 1.00, 0.30, 1.28)]);
    let upper = cabin(&[(-2.62, 0.90, 1.18, 1.185), (-2.30, 0.92, 1.24, 1.66), (-1.98, 0.93, 1.26, 2.06), (-1.60, 0.93, 1.27, 2.14), (-1.14, 0.93, 1.27, 2.14)], 0.10);
    let mut paint = vec![cab, slab(Vec3::new(0.0, 2.145, -1.55), Vec3::new(0.82, 0.045, 0.45), 0.03)];
    let rail = |a: Vec3, b: Vec3, w: f32| both(sweep(&[(a, w, 0.022), ((a + b) * 0.5 + Vec3::Y * 0.01, w, 0.022), (b, w, 0.022)], Vec3::Z, 8, 3.0));
    paint.push(rail(Vec3::new(0.905, 1.22, -2.56), Vec3::new(0.845, 2.12, -1.94), 0.040));
    paint.push(rail(Vec3::new(0.935, 1.24, -1.20), Vec3::new(0.850, 2.12, -1.20), 0.075));
    // The box: plain sides with ribs along top and bottom, and a roller door.
    let mut trim = vec![dyed(slab(Vec3::new(0.0, 1.62, 1.03), Vec3::new(1.10, 1.02, 2.08), 0.035), [0.72, 0.73, 0.74])];
    for y in [0.63, 2.61] {
        trim.push(dyed(both(slab(Vec3::new(1.105, y, 1.03), Vec3::new(0.014, 0.035, 2.06), 0.008)), CHROME));
    }
    // Our own stripes, no one's name.
    trim.push(dyed(both(slab(Vec3::new(1.104, 1.42, 1.03), Vec3::new(0.006, 0.17, 2.00), 0.003)), [0.03, 0.20, 0.30]));
    trim.push(dyed(both(slab(Vec3::new(1.104, 1.17, 1.03), Vec3::new(0.006, 0.040, 2.00), 0.003)), [0.70, 0.30, 0.05]));
    for k in 0..9 {
        trim.push(dyed(slab(Vec3::new(0.0, 0.80 + k as f32 * 0.205, 3.115), Vec3::new(0.94, 0.094, 0.014), 0.010), [0.50, 0.51, 0.53]));
    }
    trim.push(dyed(slab(Vec3::new(0.0, 0.46, 3.06), Vec3::new(1.02, 0.065, 0.10), 0.03), DARK));
    trim.push(dyed(slab(Vec3::new(0.0, 0.52, 0.95), Vec3::new(0.42, 0.10, 2.10), 0.03), DARK));
    trim.push(dyed(slab(Vec3::new(0.0, 0.44, -3.10), Vec3::new(0.84, 0.10, 0.09), 0.04), DARK));
    trim.push(dyed(slab(Vec3::new(0.0, 0.72, -3.115), Vec3::new(0.50, 0.075, 0.045), 0.02), [0.014, 0.014, 0.016]));
    trim.push(dyed(both(slab(Vec3::new(1.12, 1.50, -2.30), Vec3::new(0.055, 0.15, 0.035), 0.02)), DARK));
    trim.push(dyed(both(slab(Vec3::new(1.03, 1.42, -2.28), Vec3::new(0.09, 0.014, 0.014), 0.006)), DARK));
    for z in [-2.02, -1.22] {
        trim.push(dyed(both(slab(Vec3::new(0.992, 0.80, z), Vec3::new(0.010, 0.38, 0.006), 0.003)), [0.012, 0.012, 0.013]));
    }
    trim.extend(plate(-3.20, 0.52));
    for (a, side) in axles.iter().zip([0.985, 1.02]) {
        trim.extend(arch(side, *a, r).into_iter().map(both));
    }
    let front = lamp(0.50, 0.86, 0.80, -3.145, 0.26, 0.060);
    let back = both(slab(Vec3::new(1.00, 0.86, 3.12), Vec3::new(0.055, 0.15, 0.020), 0.015));
    (paint, vec![upper], trim, axle(0.90, r, 0.26, 8), axles, front, back)
}

/// A city bus: a long box of glass over a painted skirt.
fn bus() -> (Vec<Mesh>, Vec<Mesh>, Vec<Mesh>, Mesh, Vec<Vec3>, Mesh, Mesh) {
    let r = 0.47;
    let axles = vec![Vec3::new(0.0, r, -3.25), Vec3::new(0.0, r, 2.85)];
    let section = |z: f32, w: f32, low: f32, top: f32| across(z, &[(0.0, low), (w * 0.94, low), (w, low + 0.07), (w, (low + top) * 0.5), (w, top - 0.03), (w * 0.985, top), (0.0, top)]);
    let skirt = hull(vec![section(-5.80, 1.10, 0.40, 1.08), section(-5.70, 1.22, 0.32, 1.10), section(-5.40, 1.265, 0.30, 1.10), section(5.60, 1.265, 0.30, 1.10), section(5.74, 1.22, 0.34, 1.10), section(5.79, 1.14, 0.42, 1.08)]);
    let roof = hull(
        [(-5.72, 0.90, 2.66, 2.86), (-5.55, 1.16, 2.62, 2.99), (-5.10, 1.255, 2.62, 3.04), (5.35, 1.255, 2.62, 3.04), (5.62, 1.18, 2.62, 3.00), (5.74, 0.98, 2.66, 2.88)]
            .iter()
            .map(|&(z, w, low, top)| across(z, &[(0.0, low), (w * 0.97, low), (w, low + 0.06), (w * 0.985, low + (top - low) * 0.6), (w * 0.88, top - 0.02), (0.0, top)]))
            .collect(),
    );
    let glass = hull(vec![section(-5.76, 1.08, 1.02, 2.66), section(-5.62, 1.20, 1.02, 2.70), section(-5.35, 1.235, 1.02, 2.70), section(5.55, 1.235, 1.02, 2.70), section(5.72, 1.14, 1.02, 2.68)]);
    let mut trim = Vec::new();
    // Posts between the windows; doors on the kerb side.
    for k in 0..9 {
        let z = -4.35 + k as f32 * 1.17;
        trim.push(dyed(both(slab(Vec3::new(1.240, 1.86, z), Vec3::new(0.014, 0.80, 0.045), 0.006)), DARK));
    }
    for z in [-4.72, 0.05] {
        trim.push(dyed(slab(Vec3::new(1.262, 1.48, z), Vec3::new(0.016, 1.12, 0.62), 0.008), [0.020, 0.024, 0.028]));
        for s in [-0.62, 0.0, 0.62] {
            trim.push(dyed(slab(Vec3::new(1.280, 1.48, z + s), Vec3::new(0.010, 1.12, 0.022), 0.005), CHROME));
        }
    }
    // Where it goes: a dark field with an amber line, no words.
    trim.push(dyed(slab(Vec3::new(0.0, 2.50, -5.765), Vec3::new(0.86, 0.135, 0.030), 0.02), [0.008, 0.008, 0.009]));
    trim.push(dyed(slab(Vec3::new(0.0, 0.42, -5.76), Vec3::new(1.05, 0.10, 0.08), 0.04), DARK));
    trim.push(dyed(slab(Vec3::new(0.0, 0.44, 5.76), Vec3::new(1.05, 0.10, 0.08), 0.04), DARK));
    trim.push(dyed(both(slab(Vec3::new(1.268, 0.93, 0.0), Vec3::new(0.006, 0.055, 5.30), 0.003)), [0.70, 0.71, 0.72]));
    trim.push(dyed(slab(Vec3::new(0.0, 1.45, 5.755), Vec3::new(0.86, 0.26, 0.020), 0.01), DARK));
    // Air conditioning on the roof, mirrors like ears.
    trim.push(dyed(slab(Vec3::new(0.0, 3.10, 1.6), Vec3::new(0.78, 0.09, 1.25), 0.05), [0.60, 0.61, 0.62]));
    trim.push(dyed(slab(Vec3::new(0.0, 3.08, -2.8), Vec3::new(0.62, 0.07, 0.75), 0.04), [0.60, 0.61, 0.62]));
    trim.push(dyed(both(slab(Vec3::new(1.36, 2.12, -5.86), Vec3::new(0.055, 0.20, 0.045), 0.03)), DARK));
    trim.push(dyed(both(sweep(&[(Vec3::new(1.15, 2.66, -5.62), 0.016, 0.016), (Vec3::new(1.32, 2.58, -5.84), 0.016, 0.016), (Vec3::new(1.36, 2.32, -5.87), 0.016, 0.016)], Vec3::Z, 6, 2.0)), DARK));
    for x in [-0.34, 0.34] {
        trim.push(dyed(sweep(&[(Vec3::new(x * 0.4, 1.10, -5.80), 0.011, 0.009), (Vec3::new(x, 1.70, -5.81), 0.010, 0.008), (Vec3::new(x * 1.3, 2.10, -5.79), 0.009, 0.007)], Vec3::Z, 5, 2.0), DARK));
    }
    trim.extend(plate(5.80, 0.66));
    for a in &axles {
        trim.extend(arch(1.262, *a, r).into_iter().map(both));
    }
    let front = joined([lamp(0.66, 1.00, 0.68, -5.78, 0.14, 0.060), slab(Vec3::new(0.0, 2.50, -5.795), Vec3::new(0.62, 0.030, 0.006), 0.003)]);
    let back = both(joined([slab(Vec3::new(1.03, 0.82, 5.79), Vec3::new(0.060, 0.17, 0.018), 0.012), slab(Vec3::new(0.80, 2.82, 5.72), Vec3::new(0.11, 0.022, 0.016), 0.01)]));
    (vec![skirt, roof], vec![glass], trim, axle(1.10, r, 0.29, 10), axles, front, back)
}

pub fn build(m: Model) -> Parts {
    let (paint, glass, trim, axle, axles, front, back) = match m {
        Model::Sedan => sedan(false),
        Model::Taxi => sedan(true),
        Model::Coupe => coupe(),
        Model::Hatch => hatch(),
        Model::Van => van(),
        Model::Bus => bus(),
    };
    let (paint, glass, trim) = (joined(paint), joined(glass), joined(trim));
    // White takes the colour of whatever it is multiplied with; the rest is so dark that
    // it hardly matters.
    let mut far = vec![dyed(paint.clone(), [1.0; 3]), dyed(glass.clone(), [0.03, 0.04, 0.05]), trim.clone()];
    far.extend(axles.iter().map(|a| axle.clone().translated_by(*a)));
    let far = joined(far);
    let [mid, tiny] = CELL.map(|c| thinned(&far, c));
    Parts { paint, glass, trim, axle, axles, front_lamps: front, back_lamps: back, far: [far, mid, tiny] }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(m: &Mesh) -> (Vec3, Vec3) {
        let Some(VertexAttributeValues::Float32x3(p)) = m.attribute(Mesh::ATTRIBUTE_POSITION) else { panic!("no positions") };
        p.iter().map(|p| Vec3::from(*p)).fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(a, b), p| (a.min(p), b.max(p)))
    }

    #[test]
    fn every_vehicle_is_whole_and_fits_its_lane() {
        for m in Model::ALL {
            let p = build(m);
            let (lo, hi) = bounds(&p.far[0]);
            assert!((hi.z - lo.z - m.length()).abs() < 0.30, "{m:?} is {} long", hi.z - lo.z);
            // Mirrors and all, inside a lane of 3.15 m.
            assert!(hi.x < 1.45 && (hi.x + lo.x).abs() < 0.03, "{m:?} {lo} {hi}");
            assert!(lo.y.abs() < 0.03, "{m:?} stands {} off the road", lo.y);
            for part in [&p.paint, &p.glass, &p.axle, &p.front_lamps, &p.back_lamps] {
                assert!(volume(part) > 0.0, "{m:?} is inside out");
            }
            assert!(p.far[0].count_vertices() < 14_000, "{m:?}: {}", p.far[0].count_vertices());
            // Further away it is the same car, to the width of a pixel, for far less work.
            let faces = |m: &Mesh| m.indices().map_or(0, |i| i.len() / 3);
            for (k, most) in [(1, 3500), (2, 950)] {
                let (a, b) = bounds(&p.far[k]);
                assert!((a - lo).abs().max_element() < CELL[k - 1] && (b - hi).abs().max_element() < CELL[k - 1], "{m:?} {k}: {a} {b} for {lo} {hi}");
                assert!(faces(&p.far[k]) < most, "{m:?} {k}: {} faces of {}", faces(&p.far[k]), faces(&p.far[0]));
                assert!((volume(&p.far[k]) / volume(&p.far[0]) - 1.0).abs() < 0.32, "{m:?} {k}: {} of {}", volume(&p.far[k]), volume(&p.far[0]));
            }
            // Wheels carry it, near both ends.
            assert!(p.axles.len() == 2 && p.axles[0].z < 0.0 && p.axles[1].z > 0.0);
            let (f, b) = (bounds(&p.front_lamps), bounds(&p.back_lamps));
            assert!(f.0.z < lo.z + 0.20 && b.1.z > hi.z - 0.20, "{m:?}: lamps at {} and {}", f.0.z, b.1.z);
        }
    }
}
