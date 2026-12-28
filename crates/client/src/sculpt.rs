//! Smooth shapes for bodies and clothes, made from a few cross-sections each.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology, VertexAttributeValues};
use bevy::prelude::*;
use std::f32::consts::TAU;

/// One cross-section: height, half width, half depth, and how far its middle is
/// moved forward (negative) or back.
pub type Ring = (f32, f32, f32, f32);

/// Vertices with texture coordinates in metres, and triangles. `twins` are pairs that
/// are the same place on either side of a seam in the texture.
fn finish(pos: Vec<Vec3>, uv: Vec<[f32; 2]>, idx: Vec<u32>, twins: &[(usize, usize)]) -> Mesh {
    // By area: weighing by corners skips triangles as small as these.
    let mut nor = vec![Vec3::ZERO; pos.len()];
    for t in idx.chunks(3) {
        let [a, b, c] = [t[0], t[1], t[2]].map(|i| pos[i as usize]);
        let n = (b - a).cross(c - a);
        for i in t {
            nor[*i as usize] += n;
        }
    }
    for (a, b) in twins {
        let n = nor[*a] + nor[*b];
        (nor[*a], nor[*b]) = (n, n);
    }
    // Along the texture's u, for the weave to catch the light the right way.
    let mut tan = vec![Vec3::ZERO; pos.len()];
    for t in idx.chunks(3) {
        let [a, b, c] = [t[0], t[1], t[2]].map(|i| i as usize);
        let (e, f) = (pos[b] - pos[a], pos[c] - pos[a]);
        let (u1, v1, u2, v2) = (uv[b][0] - uv[a][0], uv[b][1] - uv[a][1], uv[c][0] - uv[a][0], uv[c][1] - uv[a][1]);
        let d = u1 * v2 - u2 * v1;
        if d.abs() > 1e-12 {
            let k = (e * v2 - f * v1) * d.signum();
            [a, b, c].iter().for_each(|i| tan[*i] += k);
        }
    }
    let nor: Vec<Vec3> = nor.iter().map(|n| n.normalize_or(Vec3::Y)).collect();
    let tan: Vec<[f32; 4]> = tan.iter().zip(&nor).map(|(t, n)| (*t - *n * t.dot(*n)).try_normalize().unwrap_or_else(|| n.any_orthonormal_vector()).extend(1.0).to_array()).collect();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos.iter().map(|p| p.to_array()).collect::<Vec<_>>())
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor.iter().map(|n| n.to_array()).collect::<Vec<_>>())
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, tan)
        .with_inserted_indices(Indices::U32(idx))
}

/// Point on a rounded box of half sizes `a`, `b`: `soft` 2 is an ellipse, more is
/// squarer.
fn outline(angle: f32, a: f32, b: f32, soft: f32) -> (f32, f32) {
    let (s, c) = angle.sin_cos();
    let f = |v: f32| v.signum() * v.abs().powf(2.0 / soft);
    (f(s) * a, -f(c) * b)
}

/// Skin over a stack of cross-sections, lowest or highest first, closed at both
/// ends. Extra sections are blended in between so that a handful gives a curve.
pub fn loft(rings: &[Ring], sides: usize, soft: f32) -> Mesh {
    const FINE: usize = 3;
    let at = |i: isize| Vec4::from(rings[i.clamp(0, rings.len() as isize - 1) as usize]);
    let mut fine: Vec<Vec4> = Vec::new();
    for i in 0..rings.len() as isize - 1 {
        let (a, b, c, d) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        for k in 0..FINE {
            // Catmull-Rom through the given sections.
            let t = k as f32 / FINE as f32;
            let v = 0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t + (3.0 * b - a - 3.0 * c + d) * t * t * t);
            fine.push(Vec4::new(v.x, v.y.max(0.002), v.z.max(0.002), v.w));
        }
    }
    fine.push(at(rings.len() as isize - 1));
    let up = fine.last().unwrap().x > fine[0].x;
    let rows: Vec<Vec<Vec3>> = fine
        .iter()
        .map(|r| {
            (0..=sides)
                .map(|s| {
                    let (x, z) = outline((s % sides) as f32 / sides as f32 * TAU, r.y, r.z, soft);
                    Vec3::new(x, r.x, z + r.w)
                })
                .collect()
        })
        .collect();
    skin(&rows, up)
}

/// Cover rows of points, each going once round and ending where it began, and close
/// both ends.
pub fn skin(rows: &[Vec<Vec3>], up: bool) -> Mesh {
    let wide = rows[0].len();
    let (mut pos, mut uv, mut idx, mut twins) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    // The same width of cloth all the way along, or threads would fan out.
    let girth = rows.iter().map(|r| r.windows(2).map(|w| w[0].distance(w[1])).sum::<f32>()).fold(0.0, f32::max);
    let mut along = 0.0;
    let middle = |r: &[Vec3]| r[..wide - 1].iter().sum::<Vec3>() / (wide - 1) as f32;
    for (k, r) in rows.iter().enumerate() {
        if k > 0 {
            along += middle(r).distance(middle(&rows[k - 1]));
        }
        twins.push((pos.len(), pos.len() + wide - 1));
        for (s, p) in r.iter().enumerate() {
            pos.push(*p);
            uv.push([s as f32 / (wide - 1) as f32 * girth, along]);
        }
    }
    let mut tri = |a: usize, b: usize, c: usize| idx.extend(if up { [a as u32, b as u32, c as u32] } else { [a as u32, c as u32, b as u32] });
    for r in 0..rows.len() - 1 {
        for s in 0..wide - 1 {
            let a = r * wide + s;
            tri(a, a + wide, a + 1);
            tri(a + 1, a + wide, a + wide + 1);
        }
    }
    let (first, last) = (pos.len(), pos.len() + 1);
    let top = (rows.len() - 1) * wide;
    for (r, v) in [(&rows[0], 0.0), (&rows[rows.len() - 1], along)] {
        pos.push(middle(r));
        uv.push([girth * 0.5, v]);
    }
    for s in 0..wide - 1 {
        tri(first, s, s + 1);
        tri(last, top + s + 1, top + s);
    }
    finish(pos, uv, idx, &twins)
}

/// A tube along a curve: points with half widths across (`side`) and through it. Bent
/// fingers, straps, laces.
pub fn sweep(path: &[(Vec3, f32, f32)], side: Vec3, sides: usize, soft: f32) -> Mesh {
    const FINE: usize = 3;
    let at = |i: isize| path[i.clamp(0, path.len() as isize - 1) as usize];
    let mut fine: Vec<(Vec3, f32, f32)> = Vec::new();
    for i in 0..path.len() as isize - 1 {
        let q = [at(i - 1), at(i), at(i + 1), at(i + 2)].map(|p| (p.0, Vec2::new(p.1, p.2)));
        for k in 0..FINE {
            let t = k as f32 / FINE as f32;
            let (t2, t3) = (t * t, t * t * t);
            let w = [-t + 2.0 * t2 - t3, 2.0 - 5.0 * t2 + 3.0 * t3, t + 4.0 * t2 - 3.0 * t3, t3 - t2].map(|w| w * 0.5);
            let p = (0..4).map(|i| q[i].0 * w[i]).sum::<Vec3>();
            let r = (0..4).map(|i| q[i].1 * w[i]).sum::<Vec2>().max(Vec2::splat(0.0006));
            fine.push((p, r.x, r.y));
        }
    }
    fine.push(at(path.len() as isize - 1));
    let rows: Vec<Vec<Vec3>> = (0..fine.len())
        .map(|i| {
            let ahead = (fine[(i + 1).min(fine.len() - 1)].0 - fine[i.saturating_sub(1)].0).normalize_or(Vec3::Y);
            let across = (side - ahead * side.dot(ahead)).normalize_or(ahead.any_orthonormal_vector());
            let through = ahead.cross(across);
            (0..=sides)
                .map(|s| {
                    let (x, z) = outline((s % sides) as f32 / sides as f32 * TAU, fine[i].1, fine[i].2, soft);
                    fine[i].0 + across * x - through * z
                })
                .collect()
        })
        .collect();
    skin(&rows, true)
}

/// A strip of some thickness round an oval, standing up: collars, belts, straps. `from`
/// and `to` are angles from straight behind (+Z), so a gap in front is easy to leave.
pub fn band((low, high): (f32, f32), (x, z): (f32, f32), thick: f32, (from, to): (f32, f32), shift: f32) -> Mesh {
    let n = (((to - from).abs() / TAU * 40.0) as usize).max(6);
    let e = thick * 0.35;
    // Cross-section with softened corners.
    let (i, o) = (-thick * 0.5, thick * 0.5);
    let section = [(i + e, low), (o - e, low), (o, low + e), (o, high - e), (o - e, high), (i + e, high), (i, high - e), (i, low + e)];
    let rows: Vec<Vec<Vec3>> = (0..=n)
        .map(|k| {
            let a = from + (to - from) * k as f32 / n as f32;
            let out = Vec3::new(a.sin(), 0.0, a.cos());
            (0..=section.len())
                .map(|i| {
                    let (r, y) = section[i % section.len()];
                    Vec3::new(out.x * (x + r), y, out.z * (z + r) + shift)
                })
                .collect()
        })
        .collect();
    skin(&rows, true)
}

/// Cloth over a grid of points, its face toward `facing`.
pub fn sheet(rows: &[Vec<Vec3>], facing: Vec3) -> Mesh {
    let wide = rows[0].len();
    let (mut pos, mut uv, mut idx) = (Vec::new(), Vec::new(), Vec::new());
    for (i, r) in rows.iter().enumerate() {
        for (k, p) in r.iter().enumerate() {
            pos.push(*p);
            uv.push([p.x, p.z]);
            if i + 1 < rows.len() && k + 1 < wide {
                let a = (i * wide + k) as u32;
                let w = wide as u32;
                let q = [[a, a + 1, a + w], [a + 1, a + w + 1, a + w]];
                let n = (rows[i][k + 1] - *p).cross(rows[i + 1][k] - *p);
                idx.extend(q.into_iter().flat_map(|t| if n.dot(facing) > 0.0 { t } else { [t[0], t[2], t[1]] }));
            }
        }
    }
    finish(pos, uv, idx, &[])
}

/// A cube of side one with its edges taken off, `bevel` of the side deep.
pub fn chamfered(bevel: f32) -> Mesh {
    let (h, c) = (0.5f32, 0.5 - bevel);
    let mut pos: Vec<Vec3> = Vec::new();
    let mut nor: Vec<Vec3> = Vec::new();
    let mut uv = Vec::new();
    let mut idx: Vec<u32> = Vec::new();
    let mut face = |p: &[Vec3], n: &[Vec3]| {
        let middle = p.iter().sum::<Vec3>() / p.len() as f32;
        let flat = (p[1] - p[0]).cross(p[2] - p[0]);
        let first = pos.len() as u32;
        for (q, m) in p.iter().zip(n) {
            pos.push(*q);
            nor.push(m.normalize());
            uv.push([q.x + q.z, q.y - q.z]);
        }
        for k in 1..p.len() as u32 - 1 {
            idx.extend(if flat.dot(middle) > 0.0 { [first, first + k, first + k + 1] } else { [first, first + k + 1, first + k] });
        }
    };
    let axis = |i: usize| Vec3::from_array(std::array::from_fn(|k| (k == i) as u8 as f32));
    for i in 0..3 {
        let (u, v) = (axis((i + 1) % 3), axis((i + 2) % 3));
        for s in [-1.0, 1.0] {
            let n = axis(i) * s;
            face(&[(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(a, b)| n * h + u * a * c + v * b * c), &[n; 4]);
            for t in [-1.0, 1.0] {
                // The edge between this side and the next, bright where it turns.
                let m = u * t;
                face(&[n * h + m * c - v * c, n * h + m * c + v * c, n * c + m * h + v * c, n * c + m * h - v * c], &[n + m * 0.35, n + m * 0.35, m + n * 0.35, m + n * 0.35]);
            }
        }
    }
    for k in 0..8 {
        let s = Vec3::new(if k & 1 == 0 { -1.0 } else { 1.0 }, if k & 2 == 0 { -1.0 } else { 1.0 }, if k & 4 == 0 { -1.0 } else { 1.0 });
        face(&[Vec3::new(h, c, c) * s, Vec3::new(c, h, c) * s, Vec3::new(c, c, h) * s], &[s; 3]);
    }
    let tan: Vec<[f32; 4]> = nor.iter().map(|n| n.any_orthonormal_vector().extend(1.0).to_array()).collect();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos.iter().map(|p| p.to_array()).collect::<Vec<_>>())
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor.iter().map(|n| n.to_array()).collect::<Vec<_>>())
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, tan)
        .with_inserted_indices(Indices::U32(idx))
}

/// Cloth as it is worn: a little lighter on ridges and darker in folds, uneven all over,
/// and dark where `panel` says another cloth is sewn in, given a place and the way it
/// faces. The colours are in the vertices, to be multiplied with the material's.
pub fn tailored(m: Mesh, panel: impl Fn(Vec3, Vec3) -> bool) -> Mesh {
    let read = |a| m.attribute(a).and_then(|v: &VertexAttributeValues| v.as_float3()).map(|v| v.iter().map(|p| Vec3::from(*p)).collect::<Vec<_>>()).unwrap_or_default();
    let (pos, nor) = (read(Mesh::ATTRIBUTE_POSITION), read(Mesh::ATTRIBUTE_NORMAL));
    // How the skin bends along its length: neighbours above and below lean apart on a
    // ridge and together in a fold.
    let mut bend = vec![0.0f32; pos.len()];
    if let Some(i) = m.indices() {
        let i: Vec<usize> = i.iter().collect();
        for t in i.chunks(3) {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                let d = pos[b] - pos[a];
                let k = (nor[b] - nor[a]).dot(d) / d.length_squared().max(1e-8);
                bend[a] += k;
                bend[b] += k;
            }
        }
    }
    let colors: Vec<[f32; 4]> = pos
        .iter()
        .zip(&nor)
        .zip(&bend)
        .map(|((p, n), k)| {
            let q = *p * 46.0;
            let uneven = (q.x.sin() * (q.y * 1.3 + 0.7).cos() + (q.z * 1.7 + q.y * 0.6).sin()) * 0.035;
            let fold = (k * 0.0016).clamp(-0.26, 0.10);
            let v = 1.0 + uneven + fold;
            let c = if panel(*p, *n) { Vec3::new(0.115, 0.125, 0.150) } else { Vec3::ONE } * v;
            [c.x, c.y, c.z, 1.0]
        })
        .collect();
    m.with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
}

/// Several shapes as one.
pub fn joined(parts: impl IntoIterator<Item = Mesh>) -> Mesh {
    let mut parts = parts.into_iter();
    let mut all = parts.next().expect("something to join");
    for p in parts {
        all.merge(&p).expect("all are made alike");
    }
    all
}

/// The same shape for the other side of the body.
pub fn mirrored(m: &Mesh) -> Mesh {
    let mut m = m.clone();
    for a in [Mesh::ATTRIBUTE_POSITION, Mesh::ATTRIBUTE_NORMAL] {
        if let Some(VertexAttributeValues::Float32x3(v)) = m.attribute_mut(a) {
            v.iter_mut().for_each(|p| p[0] = -p[0]);
        }
    }
    if let Some(VertexAttributeValues::Float32x4(v)) = m.attribute_mut(Mesh::ATTRIBUTE_TANGENT) {
        v.iter_mut().for_each(|t| (t[0], t[3]) = (-t[0], -t[3]));
    }
    if let Some(Indices::U32(i)) = m.indices_mut() {
        i.chunks_mut(3).for_each(|t| t.swap(1, 2));
    }
    m
}

/// The same lying down: sections run from the heel (+Z) to the toe (-Z), the third
/// number is half the height and the fourth how high the middle is.
pub fn loft_forward(rings: &[Ring], sides: usize, soft: f32) -> Mesh {
    loft(rings, sides, soft).rotated_by(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2))
}

/// A curved plate: part of an ellipsoid of these radii, `wide` radians to either
/// side of straight ahead (-Z) and from `low` to `high` radians up, with an edge
/// turned in so it looks as if it had some thickness.
pub fn plate(radii: Vec3, wide: f32, low: f32, high: f32) -> Mesh {
    let (n, m) = (14usize, 8usize);
    let (mut pos, mut uv) = (Vec::new(), Vec::new());
    for j in 0..=m {
        for i in 0..=n {
            let (u, v) = (i as f32 / n as f32 * 2.0 - 1.0, j as f32 / m as f32 * 2.0 - 1.0);
            // Rounded corners, and the rim sinks in.
            let rim = u.abs().max(v.abs());
            let squeeze = 1.0 - 0.16 * (u * v).abs();
            let (a, b) = (u * wide * squeeze, low + (high - low) * (v * squeeze * 0.5 + 0.5));
            let r = if rim > 0.99 { 0.90 } else { 1.0 };
            pos.push(Vec3::new(a.sin() * b.cos(), b.sin(), -a.cos() * b.cos()) * radii * r);
            uv.push([a * radii.x, b * radii.y]);
        }
    }
    let mut idx = Vec::new();
    for j in 0..m {
        for i in 0..n {
            let a = (j * (n + 1) + i) as u32;
            let up = a + n as u32 + 1;
            idx.extend([a, up, a + 1, a + 1, up, up + 1]);
        }
    }
    finish(pos, uv, idx, &[])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(m: &Mesh, a: bevy::mesh::MeshVertexAttribute) -> Vec<Vec3> {
        m.attribute(a).unwrap().as_float3().unwrap().iter().map(|p| Vec3::from(*p)).collect()
    }

    /// Volume by the divergence theorem: positive when all triangles face out.
    fn volume(m: &Mesh) -> f32 {
        let p = read(m, Mesh::ATTRIBUTE_POSITION);
        let i: Vec<usize> = m.indices().unwrap().iter().collect();
        i.chunks(3).map(|t| p[t[0]].dot(p[t[1]].cross(p[t[2]])) / 6.0).sum()
    }

    #[test]
    fn newer_shapes_are_solid_and_can_be_joined() {
        let cube = chamfered(0.08);
        assert!((volume(&cube) - 0.98).abs() < 0.02, "{}", volume(&cube));
        let finger = sweep(&[(Vec3::ZERO, 0.01, 0.01), (Vec3::Y * 0.04, 0.011, 0.011), (Vec3::new(0.0, 0.05, -0.03), 0.009, 0.009), (Vec3::new(0.0, 0.03, -0.05), 0.007, 0.007)], Vec3::X, 12, 2.0);
        let (v, thick) = (volume(&finger), 0.115 * std::f32::consts::PI * 0.0095f32.powi(2));
        assert!(v > thick * 0.6 && v < thick * 1.3, "{v} for {thick}");
        let collar = band((0.0, 0.05), (0.08, 0.07), 0.01, (-2.4, 2.4), 0.0);
        let want = 0.05 * 0.01 * 4.8 * 0.075;
        assert!((volume(&collar) / want - 1.0).abs() < 0.15, "{} for {want}", volume(&collar));
        for m in [&cube, &finger, &collar] {
            assert!((volume(&mirrored(m)) - volume(m)).abs() < 1e-6, "inside out in the mirror");
            for a in [Mesh::ATTRIBUTE_NORMAL, Mesh::ATTRIBUTE_UV_0, Mesh::ATTRIBUTE_TANGENT] {
                assert_eq!(m.attribute(a).unwrap().len(), m.count_vertices());
            }
        }
        let all = joined([cube.clone(), finger.clone(), collar.clone()]);
        assert_eq!(all.count_vertices(), cube.count_vertices() + finger.count_vertices() + collar.count_vertices());
        assert!((volume(&all) - volume(&cube) - v - volume(&collar)).abs() < 1e-5);
    }

    /// Whatever way it was built, the outside has to face out.
    #[test]
    fn shapes_are_closed_smooth_and_face_outward() {
        let up: &[Ring] = &[(0.0, 0.1, 0.08, 0.0), (0.2, 0.2, 0.1, 0.0), (0.5, 0.05, 0.05, 0.0)];
        let down: &[Ring] = &[(0.0, 0.1, 0.08, 0.0), (-0.2, 0.2, 0.1, 0.0), (-0.5, 0.05, 0.05, 0.0)];
        for m in [loft(up, 16, 2.0), loft(down, 16, 2.6), loft_forward(up, 12, 2.4)] {
            let (pos, nor) = (read(&m, Mesh::ATTRIBUTE_POSITION), read(&m, Mesh::ATTRIBUTE_NORMAL));
            let middle = pos.iter().sum::<Vec3>() / pos.len() as f32;
            let out = pos.iter().zip(&nor).filter(|(p, n)| (**p - middle).dot(**n) > 0.0).count();
            assert!(out * 10 > pos.len() * 9, "{out} of {} face out", pos.len());
            assert!(nor.iter().all(|n| (n.length() - 1.0).abs() < 1e-3));
            // Every edge is shared by exactly two triangles, once the seam of the
            // texture is closed.
            let same = |i: usize| pos.iter().position(|p| p.distance(pos[i]) < 1e-6).unwrap() as u32;
            let idx: Vec<u32> = m.indices().unwrap().iter().map(same).collect();
            let mut edges = std::collections::HashMap::new();
            for t in idx.chunks(3) {
                for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                    *edges.entry((a.min(b), a.max(b))).or_insert(0) += 1;
                }
            }
            assert!(edges.values().all(|n| *n == 2), "there is a hole in it");
        }
        let p = plate(Vec3::new(0.09, 0.07, 0.11), 1.2, -0.5, 0.5);
        let (pos, nor) = (read(&p, Mesh::ATTRIBUTE_POSITION), read(&p, Mesh::ATTRIBUTE_NORMAL));
        let out = pos.iter().zip(&nor).filter(|(p, n)| p.dot(**n) > 0.0).count();
        assert!(out * 10 > pos.len() * 9 && nor.iter().all(|n| n.length() > 0.99), "{out} of {}", pos.len());
    }
}
