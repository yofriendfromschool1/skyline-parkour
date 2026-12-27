//! What there is to use near a place: `spots x z [radius]`.
use shared::city::City;
use shared::glam::{Vec2, Vec3};

fn main() {
    let a: Vec<f32> = std::env::args().skip(1).filter_map(|v| v.parse().ok()).collect();
    let (at, r) = (Vec2::new(a[0], a[1]), a.get(2).copied().unwrap_or(60.0));
    let city = City::generate(shared::DEFAULT_SEED);
    let show = |what: &str, p: Vec3| {
        let d = Vec2::new(p.x, p.z).distance(at);
        if d < r {
            println!("{what:<8} {d:5.0} m   [{:.1}, {:.1}, {:.1}]", p.x, p.y, p.z);
        }
    };
    city.features.anchors.iter().for_each(|p| show("anchor", *p));
    city.features.doors.iter().for_each(|d| show(if d.normal.x > 0.5 { "door x" } else { "door z" }, d.pos));
    city.features.pads.iter().filter(|p| p.launch.y == 17.5).for_each(|p| show("pyramid", p.pos));
    city.buildings.iter().filter(|b| b.tower.is_some()).for_each(|b| show("tower", Vec3::new((b.min.x + b.max.x) * 0.5, b.roof, (b.min.y + b.max.y) * 0.5)));
    city.buildings.iter().for_each(|b| show(&format!("roof {:.0}", b.roof), Vec3::new((b.min.x + b.max.x) * 0.5, b.roof, (b.min.y + b.max.y) * 0.5)));
}
