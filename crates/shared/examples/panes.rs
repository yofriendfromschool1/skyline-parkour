//! Places to stand right in front of a glass facade, nearest to the start first.
use shared::city::{City, District};
use shared::glam::Vec3;
use shared::movement::STAND;
use shared::world::*;
fn main() {
    let c = City::generate(shared::DEFAULT_SEED);
    let w = c.world();
    let from = c.spawn(District::Starter).pos;
    let mut out = vec![];
    for s in c.solids.iter().filter(|s| s.surface == Surface::FacadeGlass && s.collides()) {
        for n in [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z] {
            let half = if n.x != 0.0 { s.half.x } else { s.half.z };
            let wide = if n.x != 0.0 { s.half.z } else { s.half.x };
            let side = Vec3::new(n.z, 0.0, n.x);
            for k in -8..=8 {
                let at = s.center + n * (half + 0.62) + side * (wide * k as f32 / 9.0);
                for h in 0..30 {
                    let y = s.center.y + s.half.y - 1.0 - h as f32 * 2.0;
                    let Some(f) = w.cast_ray(Vec3::new(at.x, y, at.z), Vec3::NEG_Y, 2.0).filter(|f| f.dist > 0.0 && f.normal.y > 0.9) else { continue };
                    let p = f.point + Vec3::Y * 0.03;
                    let room = w.cast_ray(p + Vec3::Y * 1.2, n, 14.0).is_none();
                    let tall = w.cast_ray(p + Vec3::Y * 3.0, -n, 2.0).is_some() && w.cast_ray(p + Vec3::Y * 0.3, -n, 2.0).is_some();
                    if room && tall && !w.overlaps(STAND, p) {
                        let yaw = shared::movement::yaw_of(-n).to_degrees();
                        out.push((p.distance(from), p, yaw, n));
                    }
                }
            }
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut shown: Vec<Vec3> = vec![];
    for (d, p, yaw, n) in out {
        if shown.iter().all(|s| s.distance(p) > 12.0) {
            println!("{d:.0} m: {:.2},{:.2},{:.2},{yaw:.0}  facing {n}", p.x, p.y, p.z);
            shown.push(p);
            if shown.len() > 14 { break; }
        }
    }
}
