//! List solids whose bounds come within `r` of a point.
use shared::{DEFAULT_SEED, city::City, glam::Vec3};
fn main() {
    let a: Vec<f32> = std::env::args().skip(1).map(|v| v.parse().unwrap()).collect();
    let (p, r) = (Vec3::new(a[0], a[1], a[2]), a[3]);
    for s in &City::generate(DEFAULT_SEED).solids {
        let (lo, hi) = s.aabb();
        if p.distance(p.clamp(lo, hi)) < r {
            println!("{:?} {:?} {:?} lo {lo:.2} hi {hi:.2}", s.role, s.surface, s.shape);
        }
    }
}
