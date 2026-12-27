//! Smooth shapes for bodies and clothes, made from a few cross-sections each.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use std::f32::consts::TAU;

/// One cross-section: height, half width, half depth, and how far its middle is
/// moved forward (negative) or back.
pub type Ring = (f32, f32, f32, f32);

fn mesh(pos: Vec<Vec3>, idx: Vec<u32>) -> Mesh {
    let uv: Vec<[f32; 2]> = pos.iter().map(|p| [p.x, p.y]).collect();
    let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos.iter().map(|p| p.to_array()).collect::<Vec<_>>())
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_indices(Indices::U32(idx));
    // By area: weighing by corners skips triangles as small as these.
    m.compute_area_weighted_normals();
    m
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
    let mut pos = Vec::with_capacity(fine.len() * sides + 2);
    for r in &fine {
        for s in 0..sides {
            let (x, z) = outline(s as f32 / sides as f32 * TAU, r.y, r.z, soft);
            pos.push(Vec3::new(x, r.x, z + r.w));
        }
    }
    let up = fine.last().unwrap().x > fine[0].x;
    let mut idx = Vec::new();
    let mut tri = |a: usize, b: usize, c: usize| idx.extend(if up { [a as u32, b as u32, c as u32] } else { [a as u32, c as u32, b as u32] });
    for r in 0..fine.len() - 1 {
        for s in 0..sides {
            let (a, b) = (r * sides + s, r * sides + (s + 1) % sides);
            tri(a, a + sides, b);
            tri(b, a + sides, b + sides);
        }
    }
    let (first, last) = (pos.len(), pos.len() + 1);
    pos.push(Vec3::new(0.0, fine[0].x, fine[0].w));
    let end = fine.last().unwrap();
    pos.push(Vec3::new(0.0, end.x, end.w));
    let top = (fine.len() - 1) * sides;
    for s in 0..sides {
        tri(first, s, (s + 1) % sides);
        tri(last, top + (s + 1) % sides, top + s);
    }
    mesh(pos, idx)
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
    let mut pos = Vec::new();
    for j in 0..=m {
        for i in 0..=n {
            let (u, v) = (i as f32 / n as f32 * 2.0 - 1.0, j as f32 / m as f32 * 2.0 - 1.0);
            // Rounded corners, and the rim sinks in.
            let rim = u.abs().max(v.abs());
            let squeeze = 1.0 - 0.16 * (u * v).abs();
            let (a, b) = (u * wide * squeeze, low + (high - low) * (v * squeeze * 0.5 + 0.5));
            let r = if rim > 0.99 { 0.90 } else { 1.0 };
            pos.push(Vec3::new(a.sin() * b.cos(), b.sin(), -a.cos() * b.cos()) * radii * r);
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
    mesh(pos, idx)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(m: &Mesh, a: bevy::mesh::MeshVertexAttribute) -> Vec<Vec3> {
        m.attribute(a).unwrap().as_float3().unwrap().iter().map(|p| Vec3::from(*p)).collect()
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
            // Every edge is shared by exactly two triangles.
            let idx: Vec<u32> = m.indices().unwrap().iter().map(|i| i as u32).collect();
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
