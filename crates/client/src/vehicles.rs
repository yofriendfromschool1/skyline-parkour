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
/// How coarse the three are, metres.
const CELL: [f32; 3] = [0.05, 0.15, 0.34];

const TYRE: [f32; 3] = [0.018, 0.018, 0.020];
const DARK: [f32; 3] = [0.030, 0.031, 0.034];
const RIM: [f32; 3] = [0.52, 0.53, 0.55];
const CHROME: [f32; 3] = [0.62, 0.63, 0.65];
const PIT: [f32; 3] = [0.007, 0.007, 0.008];
const STEEL: [f32; 3] = [0.30, 0.30, 0.31];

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

/// The side of a car from the sill to the shoulder: how high, as a share, and how far out.
/// Tucked in below, hollow along the doors, a crease that catches the light, and a shoulder.
const SIDE: [(f32, f32); 11] = [(0.0, 0.925), (0.07, 0.962), (0.22, 0.984), (0.40, 0.976), (0.56, 0.972), (0.67, 0.990), (0.705, 1.0), (0.708, 1.0), (0.82, 0.984), (0.93, 0.948), (1.0, 0.896)];

/// How far out the side is at a share of its height.
fn side_of(v: f32) -> f32 {
    let k = SIDE.iter().position(|p| p.0 >= v).unwrap_or(SIDE.len() - 1).max(1);
    let (a, b) = (SIDE[k - 1], SIDE[k]);
    a.1 + (b.1 - a.1) * ((v - a.0) / (b.0 - a.0).max(1e-4)).clamp(0.0, 1.0)
}

/// Where wheels go: the axles, and how large a wheel is.
#[derive(Clone, Copy)]
struct Wheels {
    axles: [f32; 2],
    radius: f32,
}

impl Wheels {
    /// Radius of the opening round a wheel.
    fn open(&self) -> f32 {
        self.radius * 1.155
    }

    /// Lower edge of the body where an opening is cut into it.
    fn edge(&self, z: f32) -> Option<f32> {
        self.axles.iter().map(|a| self.open().powi(2) - (z - a).powi(2)).filter(|h| *h > 0.0).map(|h| self.radius + h.sqrt()).reduce(f32::max)
    }

    /// How much wider the body is over the wheels.
    fn flare(&self, z: f32) -> f32 {
        self.axles.iter().map(|a| 0.022 * (-((z - a) / (self.radius * 1.35)).powi(2)).exp()).sum()
    }
}

/// The body at any place along it.
fn at(st: &[Station], z: f32) -> Station {
    let k = st.iter().position(|s| s.0 >= z).unwrap_or(st.len() - 1).max(1);
    let (a, b) = (Vec4::from(st[k - 1]), Vec4::from(st[k]));
    a.lerp(b, ((z - a.x) / (b.x - a.x).max(1e-4)).clamp(0.0, 1.0)).into()
}

/// A point on the side of the body: along it, and at a share of its height.
fn on_side(st: &[Station], wheels: &Wheels, z: f32, v: f32) -> Vec3 {
    let (_, w, low, top) = at(st, z);
    let swell = (v * 1.6).min(1.0) * (1.0 - v * 0.6);
    Vec3::new(w * side_of(v) + wheels.flare(z) * swell, low + (top - low) * v, z)
}

/// The painted lower body, open over the wheels.
fn body(st: &[Station], wheels: &Wheels) -> Mesh {
    let fine = smooth(st, 5);
    let (z0, z1) = (fine[0].0, fine[fine.len() - 1].0);
    // Every hand's breadth, closer at the ends and exactly where the openings begin.
    let mut zs: Vec<f32> = fine.iter().map(|s| s.0).filter(|z| *z < z0 + 0.35 || *z > z1 - 0.35).collect();
    let n = ((z1 - z0) / 0.095) as i32;
    zs.extend((1..n).map(|k| z0 + (z1 - z0) * k as f32 / n as f32).filter(|z| (z0 + 0.35..z1 - 0.35).contains(z)));
    for a in wheels.axles {
        let r = wheels.open();
        zs.extend([-1.0f32, -0.999, -0.97, -0.90, -0.78, -0.62, 0.62, 0.78, 0.90, 0.97, 0.999, 1.0].map(|k| a + r * k));
    }
    zs.sort_by(f32::total_cmp);
    zs.dedup_by(|a, b| (*a - *b).abs() < 1e-5);
    hull(
        zs.iter()
            .map(|&z| {
                let (_, w, low, top) = at(&fine, z);
                let edge = wheels.edge(z).map_or(low, |e| e.max(low));
                let inner = w * 0.70;
                let mut half = vec![(0.0, low + 0.03), (inner, low), (inner, edge)];
                let lip = on_side(&fine, wheels, z, ((edge - low) / (top - low)).clamp(0.0, 1.0)).x;
                // Twice, or the light would run round the edge.
                half.extend([(lip - 0.012, edge), (lip, edge + 0.004)]);
                half.extend(SIDE.iter().map(|(v, _)| {
                    let p = on_side(&fine, wheels, z, *v);
                    if p.y < edge + 0.006 { (lip, edge + 0.006 + v * 0.002) } else { (p.x, p.y) }
                }));
                let h = top - low;
                half.extend([(w * 0.80, top + h * 0.012), (w * 0.795, top + h * 0.012), (w * 0.52, top + h * 0.040), (0.0, top + h * 0.052)]);
                across(z, &half)
            })
            .collect(),
    )
}

/// A thin line on the side of a body, through these places (along it, share of its height).
fn seam(st: &[Station], wheels: &Wheels, path: &[(f32, f32)], wide: f32) -> Mesh {
    let fine = smooth(st, 5);
    let mut rows: Vec<(Vec3, f32, f32)> = vec![];
    for (k, w) in path.windows(2).enumerate() {
        for i in 0..=5 {
            if i == 0 && k > 0 {
                continue;
            }
            let t = i as f32 / 5.0;
            rows.push((on_side(&fine, wheels, w[0].0 + (w[1].0 - w[0].0) * t, w[0].1 + (w[1].1 - w[0].1) * t), wide, 0.0035));
        }
    }
    let upright = (path[0].0 - path[path.len() - 1].0).abs() < 0.3;
    both(sweep(&rows, if upright { Vec3::Z } else { Vec3::Y }, 5, 2.0))
}

/// The inside of an opening: a dark sleeve over the wheel, and a wall behind it.
fn well(st: &[Station], wheels: &Wheels, z: f32) -> Vec<Mesh> {
    let (_, w, low, _) = at(st, z);
    let (r, deep) = (wheels.open() * 0.994, w * 0.145);
    let rows: Vec<(Vec3, f32, f32)> = (0..=9)
        .map(|k| {
            let a = -0.10 + k as f32 / 9.0 * (std::f32::consts::PI + 0.20);
            (Vec3::new(w * 0.835, (wheels.radius + a.sin() * r).max(low * 0.8), z + a.cos() * r), deep, 0.006)
        })
        .collect();
    let back = hull(
        [(0.0, 1.0), (0.02, 1.0)]
            .iter()
            .map(|(x, k)| {
                (0..=18)
                    .map(|i| {
                        let a = (i % 18) as f32 / 18.0 * TAU;
                        Vec3::new(w * 0.69 + x, (wheels.radius + a.sin() * r * k).max(0.12), z + a.cos() * r * k)
                    })
                    .collect()
            })
            .collect(),
    );
    vec![dyed(both(sweep(&rows, Vec3::X, 4, 8.0)), PIT), dyed(both(back), PIT)]
}

/// A plain painted body without openings, for the cab of a van.
fn shell(st: &[Station]) -> Mesh {
    hull(smooth(st, 3).iter().map(|&(z, w, low, top)| { let h = top - low; let mut half = vec![(0.0, low), (w * 0.82, low)]; half.extend(SIDE.iter().map(|(v, k)| (w * k, low + h * v))); half.extend([(w * 0.45, top + h * 0.035), (0.0, top + h * 0.045)]); across(z, &half) }).collect())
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

/// Two wheels on an axle at the origin: a tyre with grooves and a bulging side, a rim with
/// spokes in pairs, and behind them the disc and a caliper.
fn axle(track: f32, radius: f32, width: f32, spokes: usize) -> Mesh {
    let (w, r) = (width * 0.5, radius);
    let rim = r * 0.735;
    let groove = |x: f32| [(x - 0.010, r), (x - 0.007, r - 0.010), (x + 0.007, r - 0.010), (x + 0.010, r)];
    let mut line = vec![(-w * 0.80, rim * 0.96), (-w * 0.98, rim * 1.06), (-w, r * 0.90), (-w * 0.80, r * 0.988)];
    for x in [-w * 0.42, 0.0, w * 0.42] {
        line.extend(groove(x));
    }
    line.extend([(w * 0.80, r * 0.988), (w, r * 0.90), (w * 0.99, rim * 1.07), (w * 0.86, rim * 0.985)]);
    let tyre = turned(Vec3::X * track, &line, 24);
    // The rim is a drum with a lip; one sees right into it.
    let drum = turned(Vec3::X * track, &[(-w * 0.10, rim * 0.90), (w * 0.10, rim * 0.93)], 18);
    let lip = turned(Vec3::X * track, &[(w * 0.62, rim * 0.995), (w * 0.93, rim * 1.0), (w * 0.95, rim * 0.965), (w * 0.86, rim * 0.930), (w * 0.62, rim * 0.925)], 24);
    let disc = turned(Vec3::X * track, &[(w * 0.16, rim * 0.72), (w * 0.24, rim * 0.72), (w * 0.24, rim * 0.40), (w * 0.38, rim * 0.36)], 18);
    let hub = turned(Vec3::X * track, &[(w * 0.30, r * 0.16), (w * 0.72, r * 0.145), (w * 0.80, r * 0.10), (w * 0.82, r * 0.04)], 10);
    let mut parts = vec![dyed(tyre, TYRE), dyed(drum, DARK), dyed(lip, RIM), dyed(disc, STEEL), dyed(hub, RIM)];
    for k in 0..spokes {
        for lean in [-1.0f32, 1.0] {
            let a = k as f32 / spokes as f32 * TAU;
            let (near, far) = (a + lean * 0.10, a + lean * TAU / spokes as f32 * 0.17);
            let out = |a: f32| Vec3::new(0.0, a.sin(), a.cos());
            let m = sweep(&[(Vec3::X * (track + w * 0.70) + out(near) * r * 0.12, r * 0.050, w * 0.10), (Vec3::X * (track + w * 0.78) + out((near + far) * 0.5) * rim * 0.52, r * 0.034, w * 0.10), (Vec3::X * (track + w * 0.76) + out(far) * rim * 0.955, r * 0.040, w * 0.12)], out(a).cross(Vec3::X), 5, 3.0);
            parts.push(dyed(m, RIM));
        }
    }
    parts.push(dyed(turned(Vec3::ZERO, &[(0.0, 0.05), (track, 0.05)], 6), DARK));
    both(joined(parts))
}

/// The caliper that grips a disc. It does not turn, so it belongs to the body.
fn caliper(track: f32, radius: f32, z: f32) -> Mesh {
    let c = Vec3::new(track + 0.022, radius + radius * 0.16, z + radius * 0.40);
    dyed(both(slab(c, Vec3::new(0.030, 0.085, 0.040), 0.012)), [0.30, 0.018, 0.014])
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

/// Front and back of a car, as far out as the body is there: something flat bent round it.
/// `x` from and to, `y`, half its height; `proud` metres before the skin.
fn wrap(st: &[Station], front: bool, x: (f32, f32), y: f32, tall: f32, proud: f32) -> Mesh {
    let fine = smooth(st, 5);
    let rows: Vec<&Station> = if front { fine.iter().collect() } else { fine.iter().rev().collect() };
    let out = if front { -1.0 } else { 1.0 };
    let on = |x: f32| {
        let k = rows.iter().position(|(_, w, low, top)| w * side_of(((y - low) / (top - low)).clamp(0.0, 1.0)) >= x.abs() && *top >= y - 0.02).unwrap_or(rows.len() / 3);
        // Between two rows, or it would go round the corner in steps.
        let z = if k == 0 { rows[0].0 } else {
            let reach = |s: &Station| s.1 * side_of(((y - s.2) / (s.3 - s.2)).clamp(0.0, 1.0));
            let (a, b) = (rows[k - 1], rows[k]);
            let t = ((x.abs() - reach(a)) / (reach(b) - reach(a)).max(1e-4)).clamp(0.0, 1.0);
            a.0 + (b.0 - a.0) * t
        };
        Vec3::new(x, y, z + out * proud)
    };
    let path: Vec<(Vec3, f32, f32)> = (0..=9).map(|k| (on(x.0 + (x.1 - x.0) * k as f32 / 9.0), tall, 0.010)).collect();
    sweep(&path, Vec3::Y, 6, 6.0)
}

fn car(s: &Shell) -> (Vec<Mesh>, Vec<Mesh>, Vec<Mesh>, Mesh, Vec<Vec3>, Mesh, Mesh) {
    let st = s.body;
    let wheels = Wheels { axles: s.axles, radius: s.radius };
    let (z0, z1) = (st[0].0, st[st.len() - 1].0);
    let mut paint = vec![body(st, &wheels)];
    let glass = vec![cabin(s.cabin, s.lean)];
    let mut trim = Vec::new();
    // Roof skin and the pillars that carry it.
    let (r0, r1, rw, ry) = s.roof;
    let mid = (r0 + r1) * 0.5;
    paint.push(hull([(r0, 0.90, 0.0), (r0 + 0.10, 1.0, 0.012), (mid, 1.02, 0.030), (r1 - 0.10, 1.0, 0.012), (r1, 0.92, -0.004)].iter().map(|(z, k, up)| across(*z, &[(0.0, ry - 0.030 + up), (rw * k, ry - 0.045 + up), (rw * k + 0.020, ry - 0.022 + up), (rw * k * 0.88, ry + 0.009 + up), (rw * k * 0.86, ry + 0.010 + up), (0.0, ry + 0.022 + up)])).collect()));
    let rail = |from: Vec3, to: Vec3, a: f32, b: f32| both(sweep(&[(from, a, b), ((from + to) * 0.5 + Vec3::Y * 0.025, a * 0.9, b), (to, a, b)], Vec3::Z, 8, 3.0));
    paint.push(rail(s.feet[0], Vec3::new(rw + 0.005, ry - 0.030, r0 + 0.05), 0.040, 0.026));
    // The one behind is as wide as a hand is long, and runs out under the roof.
    let (foot, head) = (s.feet[1], Vec3::new(rw - 0.004, ry - 0.050, r1 - 0.10));
    paint.push(both(sweep(&[(foot, 0.105, 0.024), (foot.lerp(head, 0.5) + Vec3::Y * 0.018, 0.085, 0.024), (foot.lerp(head, 0.86), 0.055, 0.020), (head, 0.030, 0.012)], Vec3::Z, 8, 3.0)));
    if let Some(z) = s.middle {
        let foot = s.feet[0].x.max(s.feet[1].x) + 0.005;
        trim.push(dyed(rail(Vec3::new(foot, s.feet[0].y + 0.02, z), Vec3::new(rw + 0.012, ry - 0.045, z + 0.04), 0.050, 0.012), PIT));
    }
    // Rubber and a bright line where the windows meet the doors, and a fin on the roof.
    let belt = |t: f32| s.feet[0].lerp(s.feet[1], t) + Vec3::new(0.020, 0.006 - 0.05 * (t - 0.5).powi(2), 0.0);
    trim.push(dyed(both(sweep(&(0..=6).map(|k| (belt(k as f32 / 6.0), 0.009, 0.010)).collect::<Vec<_>>(), Vec3::Y, 5, 3.0)), CHROME));
    paint.push(sweep(&[(Vec3::new(0.0, ry + 0.030, r1 - 0.26), 0.022, 0.012), (Vec3::new(0.0, ry + 0.062, r1 - 0.16), 0.014, 0.024), (Vec3::new(0.0, ry + 0.070, r1 - 0.09), 0.006, 0.010)], Vec3::X, 6, 2.0));
    // Mirrors on short arms: painted caps, black below, glass behind.
    let m = s.feet[0] + Vec3::new(0.135, 0.095, 0.21);
    paint.push(both(slab(m + Vec3::Y * 0.012, Vec3::new(0.105, 0.050, 0.055), 0.035)));
    trim.push(dyed(both(slab(m - Vec3::Y * 0.030, Vec3::new(0.100, 0.022, 0.050), 0.016)), DARK));
    trim.push(dyed(both(slab(m + Vec3::new(0.0, 0.004, 0.054), Vec3::new(0.086, 0.044, 0.004), 0.003)), [0.10, 0.12, 0.14]));
    trim.push(dyed(both(slab(m - Vec3::new(0.095, 0.050, 0.0), Vec3::new(0.05, 0.012, 0.022), 0.01)), DARK));
    // Shut lines: down the ends of the doors, along the sill, over the bonnet and the boot.
    let gap = |path: &[(f32, f32)]| dyed(seam(st, &wheels, path, 0.0042), PIT);
    let clear = |z: f32| s.axles.iter().all(|a| (z - a).abs() > wheels.open() + 0.03);
    for (k, z) in s.doors.iter().enumerate() {
        // Behind the last door it follows the wheel.
        let foot = if clear(*z) { 0.10 } else { 0.62 };
        trim.push(gap(&[(*z - 0.03, foot), (*z, 0.45f32.max(foot)), (*z + 0.02, 0.98)]));
        if k > 0 {
            let p = on_side(&smooth(st, 5), &wheels, z - 0.20, 0.80);
            paint.push(both(slab(p + Vec3::X * 0.004, Vec3::new(0.012, 0.013, 0.080), 0.008)));
            trim.push(dyed(both(slab(p - Vec3::new(0.0, 0.016, 0.0), Vec3::new(0.006, 0.006, 0.070), 0.003)), PIT));
        }
    }
    let (first, last) = (s.doors[0], s.doors[s.doors.len() - 1]);
    let (a0, a1) = (s.axles[0] + wheels.open() + 0.05, s.axles[1] - wheels.open() - 0.05);
    trim.push(gap(&[(first.max(a0), 0.105), (last.min(a1), 0.105)]));
    let top = |z: f32, x: f32| {
        let (_, w, low, top) = at(&smooth(st, 5), z);
        Vec3::new(w * x, top + (top - low) * (0.052 - 0.042 * x * x) + 0.001, z)
    };
    for (from, to) in [(z0 + 0.20, s.feet[0].z - 0.04), (s.feet[1].z + 0.10, z1 - 0.10)] {
        if to - from > 0.12 {
            let edge: Vec<(Vec3, f32, f32)> = (0..=5).map(|k| (top(from + (to - from) * k as f32 / 5.0, 0.80), 0.0042, 0.003)).collect();
            trim.push(dyed(both(sweep(&edge, Vec3::X, 5, 2.0)), PIT));
            let end = if from < 0.0 { from } else { to };
            let line: Vec<(Vec3, f32, f32)> = (-4..=4).map(|k| (top(end, k as f32 / 5.0), 0.0042, 0.003)).collect();
            trim.push(dyed(sweep(&line, Vec3::Z, 5, 2.0), PIT));
        }
    }
    // Two folds along the bonnet.
    let fold: Vec<(Vec3, f32, f32)> = (0..=5).map(|k| { let t = k as f32 / 5.0; (top(z0 + 0.30 + (s.feet[0].z - z0 - 0.42) * t, 0.42 + 0.16 * t) - Vec3::Y * 0.004, 0.030, 0.007) }).collect();
    paint.push(both(sweep(&fold, Vec3::X, 6, 2.0)));
    // Sills, and dark plastic low on both ends: splitter, mouth, diffuser.
    trim.push(dyed(both(slab(Vec3::new(s.wide * 0.930, at(st, 0.0).2 + 0.012, (a0 + a1) * 0.5), Vec3::new(0.045, 0.040, (a1 - a0) * 0.5), 0.02)), DARK));
    let (low, fw) = (st[1].2, st[1].1);
    let y = |k: f32| st[1].2 + (st[1].3 - st[1].2) * k;
    trim.push(dyed(wrap(st, true, (-fw * 0.93, fw * 0.93), low + 0.045, 0.030, 0.020), DARK));
    trim.push(dyed(wrap(st, true, (-fw * 0.60, fw * 0.60), y(0.36), 0.075, 0.004), PIT));
    for k in 0..4 {
        trim.push(dyed(wrap(st, true, (-fw * 0.58, fw * 0.58), y(0.36) - 0.050 + k as f32 * 0.033, 0.0045, 0.014), STEEL));
    }
    for x in [(-fw * 0.94, -fw * 0.68), (fw * 0.68, fw * 0.94)] {
        trim.push(dyed(wrap(st, true, x, y(0.30), 0.060, 0.004), PIT));
    }
    let bw = st[st.len() - 2].1;
    let ry0 = st[st.len() - 2].2;
    trim.push(dyed(wrap(st, false, (-bw * 0.90, bw * 0.90), ry0 + 0.075, 0.075, 0.008), DARK));
    for x in [-0.42, -0.21, 0.0, 0.21, 0.42] {
        trim.push(dyed(slab(Vec3::new(x, ry0 + 0.030, z1 - 0.10), Vec3::new(0.008, 0.045, 0.13), 0.005), PIT));
    }
    trim.extend(plate(z0 - 0.030, y(0.36)));
    trim.extend(plate(z1 + 0.016, ry0 + 0.26));
    let axles: Vec<Vec3> = s.axles.iter().map(|z| Vec3::new(0.0, s.radius, *z)).collect();
    let track = s.wide - 0.108;
    for a in &axles {
        trim.extend(well(st, &wheels, a.z));
        trim.push(caliper(track, s.radius, a.z));
    }
    // Lamps: a housing of black glass with a line of light over all of the front, two
    // small lenses on either side, and a ribbon of red from edge to edge behind.
    let (fx0, fx1, fy) = s.front_lamp;
    trim.push(dyed(both(wrap(st, true, (fx0, fx1 + 0.05), fy - 0.018, 0.040, 0.010)), PIT));
    let mut front = vec![wrap(st, true, (-fx1 - 0.05, fx1 + 0.05), fy + 0.026, 0.0095, 0.022)];
    for k in 0..2 {
        let x = fx0 + (fx1 - fx0) * (0.30 + 0.42 * k as f32);
        front.push(both(wrap(st, true, (x - 0.050, x + 0.050), fy - 0.020, 0.018, 0.020)));
    }
    let (bx0, bx1, by) = s.back_lamp;
    trim.push(dyed(wrap(st, false, (-bx1 - 0.03, bx1 + 0.03), by, 0.036, 0.008), PIT));
    let back = vec![wrap(st, false, (-bx1 - 0.02, bx1 + 0.02), by + 0.008, 0.0115, 0.020), both(wrap(st, false, (bx0.max(0.42), bx1), by - 0.014, 0.0085, 0.020))];
    (paint, glass, trim, axle(track, s.radius, 0.225, s.spokes), axles, joined(front), joined(back))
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
        front_lamp: (0.40, 0.78, 0.625),
        back_lamp: (0.34, 0.80, 0.820),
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
        spokes: 6,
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
    let st = [(-3.13, 0.80, 0.42, 0.86), (-3.02, 0.94, 0.34, 1.02), (-2.60, 0.99, 0.30, 1.19), (-2.10, 1.00, 0.30, 1.27), (-1.40, 1.00, 0.30, 1.28), (-1.12, 1.00, 0.30, 1.28)];
    let cab = shell(&st);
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
    // A wide mouth with bars, and housings for the lamps beside it.
    trim.push(dyed(wrap(&st, true, (-0.56, 0.56), 0.645, 0.075, 0.006), PIT));
    for k in 0..4 {
        trim.push(dyed(wrap(&st, true, (-0.54, 0.54), 0.594 + k as f32 * 0.034, 0.0050, 0.016), STEEL));
    }
    trim.push(dyed(both(wrap(&st, true, (0.46, 0.90), 0.785, 0.048, 0.008)), PIT));
    trim.push(dyed(both(slab(Vec3::new(1.12, 1.50, -2.30), Vec3::new(0.055, 0.15, 0.035), 0.02)), DARK));
    trim.push(dyed(both(slab(Vec3::new(1.03, 1.42, -2.28), Vec3::new(0.09, 0.014, 0.014), 0.006)), DARK));
    for z in [-2.02, -1.22] {
        trim.push(dyed(both(slab(Vec3::new(0.992, 0.80, z), Vec3::new(0.010, 0.38, 0.006), 0.003)), [0.012, 0.012, 0.013]));
    }
    trim.extend(plate(-3.20, 0.52));
    for (a, side) in axles.iter().zip([0.985, 1.02]) {
        trim.extend(arch(side, *a, r).into_iter().map(both));
    }
    // A line of light over all of the front with two lenses a side; behind, a tall ribbon at
    // either edge and a third light above the door.
    let mut front = vec![wrap(&st, true, (-0.90, 0.90), 0.822, 0.0095, 0.022)];
    for x in [0.58, 0.74] {
        front.push(both(wrap(&st, true, (x - 0.056, x + 0.056), 0.772, 0.020, 0.018)));
    }
    let front = joined(front);
    trim.push(dyed(both(slab(Vec3::new(1.020, 0.98, 3.118), Vec3::new(0.052, 0.30, 0.010), 0.008)), PIT));
    let back = joined([both(slab(Vec3::new(1.030, 0.98, 3.130), Vec3::new(0.013, 0.28, 0.010), 0.005)), both(slab(Vec3::new(0.996, 0.80, 3.130), Vec3::new(0.013, 0.10, 0.010), 0.005)), slab(Vec3::new(0.0, 2.665, 3.09), Vec3::new(0.34, 0.011, 0.012), 0.005)]);
    (paint, vec![upper], trim, axle(0.90, r, 0.26, 5), axles, front, back)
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
    // The skirt once more as stations, for whatever is wrapped round its ends.
    let st = [(-5.80, 1.10, 0.40, 1.08), (-5.70, 1.22, 0.32, 1.10), (-5.40, 1.265, 0.30, 1.10), (5.60, 1.265, 0.30, 1.10), (5.74, 1.22, 0.34, 1.10), (5.79, 1.14, 0.42, 1.08)];
    trim.push(dyed(wrap(&st, true, (-0.62, 0.62), 0.665, 0.070, 0.006), PIT));
    for k in 0..3 {
        trim.push(dyed(wrap(&st, true, (-0.60, 0.60), 0.625 + k as f32 * 0.040, 0.0055, 0.016), STEEL));
    }
    trim.push(dyed(both(wrap(&st, true, (0.68, 1.06), 0.735, 0.055, 0.008)), PIT));
    trim.push(dyed(both(wrap(&st, false, (0.74, 1.10), 0.800, 0.110, 0.008)), PIT));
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
    let lens = |x: f32| both(wrap(&st, true, (x - 0.060, x + 0.060), 0.715, 0.022, 0.018));
    let front = joined([wrap(&st, true, (-1.06, 1.06), 0.778, 0.0100, 0.022), lens(0.78), lens(0.95), slab(Vec3::new(0.0, 2.50, -5.795), Vec3::new(0.62, 0.030, 0.006), 0.003)]);
    let back = joined([both(wrap(&st, false, (0.78, 1.08), 0.880, 0.0110, 0.020)), both(wrap(&st, false, (0.78, 1.08), 0.800, 0.0110, 0.020)), both(wrap(&st, false, (0.78, 1.08), 0.720, 0.0110, 0.020)), slab(Vec3::new(0.0, 2.83, 5.735), Vec3::new(0.80, 0.011, 0.012), 0.005)]);
    (vec![skirt, roof], vec![glass], trim, axle(1.10, r, 0.29, 5), axles, front, back)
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
    let far = CELL.map(|c| thinned(&far, c));
    Parts { paint, glass, trim, axle, axles, front_lamps: front, back_lamps: back, far }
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
            assert!(p.far[0].count_vertices() < 18_000, "{m:?}: {}", p.far[0].count_vertices());
            // Further away it is the same car, to the width of a pixel, for far less work.
            let faces = |m: &Mesh| m.indices().map_or(0, |i| i.len() / 3);
            println!("{m:?}: {:?} faces", [0, 1, 2].map(|k| faces(&p.far[k])));
            for (k, most) in [(0, 12_500), (1, 3400), (2, 1050)] {
                let (a, b) = bounds(&p.far[k]);
                assert!((a - lo).abs().max_element() < CELL[k] && (b - hi).abs().max_element() < CELL[k], "{m:?} {k}: {a} {b} for {lo} {hi}");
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
