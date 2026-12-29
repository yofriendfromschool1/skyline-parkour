//! Pictures of light that hang before the houses, where the city is loudest: in Neon Midtown
//! and here and there Downtown. In lines, as projectors draw them, with their projectors on
//! a rail below. Nobody can bump into light.

use super::*;
use shared::city::{District, PITCH};

/// Lines in one picture. Light lies on most of each, and the wall shows through the rest.
const LINES: usize = 34;
const FULL: f32 = 0.80;

struct Panel {
    /// Middle, the way out, half the width.
    at: Vec3,
    out: Vec3,
    wide: f32,
    sign: usize,
}

fn panels(city: &City) -> Vec<Panel> {
    let mut r = Rng::new(city.seed ^ 0x4010_61A4);
    let mut all: Vec<Panel> = vec![];
    if city.mode == shared::GameMode::Reborn {
        // Dense vibrant City of Vera holographic billboards across canyon facades.
        let foundry_c = Vec2::new(-145.0, -455.0);
        for b in &city.buildings {
            if b.roof < 20.0 || b.district == District::Spire || all.len() >= 240 {
                continue;
            }
            let (c, half) = ((b.min + b.max) * 0.5, (b.max - b.min) * 0.5);
            // Keep The Foundry's warm amber interior hall free of exterior hologram bleed.
            if c.distance(foundry_c) < 62.0 {
                continue;
            }
            if half.min_element() < 6.5 || !r.chance(0.48) {
                continue;
            }
            let face_pick = r.below(4);
            let out = match face_pick {
                0 => Vec2::X,
                1 => Vec2::NEG_X,
                2 => Vec2::Y,
                _ => Vec2::NEG_Y,
            };
            let along = Vec2::new(-out.y, out.x);
            let room = half.dot(along.abs());
            let wide = r.range(5.4, 8.8).min(room - 1.0);
            if wide < 3.6 {
                continue;
            }
            let y = r.range(12.0, (b.roof - 6.0).clamp(12.5, 42.0));
            let s = r.range(-0.6, 0.6) * (room - wide - 0.5).max(0.0);
            let face = c + out * (half.dot(out.abs()) + 1.15) + along * s;
            let sign = if b.district == District::Construction && r.chance(0.45) { 15 } else { 8 + r.below(8) };
            all.push(Panel { at: Vec3::new(face.x, y, face.y), out: Vec3::new(out.x, 0.0, out.y), wide, sign });
            if b.roof >= 58.0 && all.len() < 240 {
                let out2 = -out;
                let along2 = Vec2::new(-out2.y, out2.x);
                let face2 = c + out2 * (half.dot(out2.abs()) + 1.15) + along2 * (-s * 0.5);
                all.push(Panel {
                    at: Vec3::new(face2.x, (b.roof * 0.64).min(b.roof - 7.0), face2.y),
                    out: Vec3::new(out2.x, 0.0, out2.y),
                    wide: (wide * 0.92).max(4.0),
                    sign: 8 + r.below(8),
                });
            }
        }
        return all;
    }
    for b in &city.buildings {
        let share = match b.district {
            District::Midtown => 0.17,
            District::Downtown => 0.05,
            _ => 0.0,
        };
        let (c, half) = ((b.min + b.max) * 0.5, (b.max - b.min) * 0.5);
        if !r.chance(share) || b.roof < 19.0 || half.min_element() < 7.0 {
            continue;
        }
        // On the side towards the street: away from the middle of the block.
        let block = ((c / PITCH).floor() + 0.5) * PITCH;
        let off = c - block;
        let out = if off.x.abs() > off.y.abs() { Vec2::X * off.x.signum() } else { Vec2::Y * off.y.signum() };
        let along = Vec2::new(-out.y, out.x);
        let room = half.dot(along.abs());
        let wide = r.range(4.2, 6.6).min(room - 1.2);
        let y = r.range(10.5, (b.roof - 5.5).clamp(11.0, 27.0));
        let s = r.range(-1.0, 1.0) * (room - wide - 0.6);
        let face = c + out * (half.dot(out.abs()) + 1.15) + along * s;
        all.push(Panel { at: Vec3::new(face.x, y, face.y), out: Vec3::new(out.x, 0.0, out.y), wide, sign: r.below(textures::SIGNS) });
    }
    all
}

pub fn build(city: &City) -> BTreeMap<Look, Batch> {
    let mut all: BTreeMap<Look, Batch> = BTreeMap::new();
    let mut things = vec![];
    for p in panels(city) {
        let right = Vec3::Y.cross(p.out);
        let high = p.wide * 0.5;
        let b = all.entry(Look::Holo).or_default();
        let o = Vec2::new((p.sign % 4) as f32 * 0.25, (p.sign / 4) as f32 * 0.25);
        for k in 0..LINES {
            let (v0, v1) = (k as f32 / LINES as f32, (k as f32 + FULL) / LINES as f32);
            let y = |v: f32| Vec3::Y * high * (1.0 - 2.0 * v);
            let at = |u: f32, v: f32| p.at + right * p.wide * u + y(v);
            let uv = |u: f32, v: f32| o + Vec2::new(u * 0.25, v * 0.25);
            // Weaker towards the top, the further from the lamp.
            let c = Vec3::splat(0.62 + 0.38 * v0);
            b.quad([at(-1.0, v1), at(1.0, v1), at(1.0, v0), at(-1.0, v0)], p.out, (right, Vec3::NEG_Y), [uv(0.008, v1), uv(0.992, v1), uv(0.992, v0), uv(0.008, v0)], c);
        }
        let foot = p.at - Vec3::Y * (high + 0.34);
        let turn = if p.out.x.abs() > 0.5 { Vec3::new(0.07, 0.05, p.wide) } else { Vec3::new(p.wide, 0.05, 0.07) };
        things.push(Solid::block(foot, turn, Surface::Metal, Role::Decor).tinted(0.1));
        for s in [-0.8f32, 0.0, 0.8] {
            things.push(Solid::block(foot + right * p.wide * s + Vec3::Y * 0.09, Vec3::new(0.11, 0.05, 0.11), Surface::NeonCyan, Role::Decor));
            // Held by an arm from the wall.
            let arm = Vec3::new(p.out.x.abs() * 0.56 + 0.03, 0.03, p.out.z.abs() * 0.56 + 0.03);
            things.push(Solid::block(foot + right * p.wide * s - p.out * 0.58, arm, Surface::Metal, Role::Decor).tinted(0.1));
        }
    }
    let mut by = BTreeMap::new();
    for (k, s) in things.iter().enumerate() {
        emit(&mut by, s, k, Grade::Fine);
    }
    for ((.., look), b) in by {
        all.entry(look).or_default().append(b);
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_hangs_only_where_the_city_is_loud() {
        let city = City::generate(shared::DEFAULT_SEED);
        let all = panels(&city);
        assert!((14..90).contains(&all.len()), "{}", all.len());
        for p in &all {
            let d = city.district_at(p.at).expect("within the city");
            assert!(matches!(d, District::Midtown | District::Downtown), "{d:?} at {}", p.at);
            assert!(p.at.y > 10.0 && p.wide > 3.0);
        }
    }
}
