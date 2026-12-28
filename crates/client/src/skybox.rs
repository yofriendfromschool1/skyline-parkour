//! The skies: painted cubemaps of gradient, clouds, stars and city glow.

use crate::textures::Noise;
use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension};
use shared::BoxWorld;
use shared::city::City;
use shared::rng::Rng;
use shared::world::{CollisionWorld, Role, Solid, Surface};
use std::f32::consts::TAU;

/// Everything the sky needs to know about a time of day.
#[derive(Clone, Copy)]
pub struct SkyLook {
    pub zenith: Vec3,
    pub horizon: Vec3,
    pub below: Vec3,
    pub sun_dir: Vec3,
    pub sun: Vec3,
    /// Glow around the sun: strength and tightness.
    pub halo: Vec2,
    pub cloud: Vec3,
    pub cover: f32,
    pub stars: f32,
    /// City light on the horizon.
    pub city_glow: Vec3,
}

/// What a sky image is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Use {
    /// The whole sky, seen directly.
    Painted,
    /// Only what belongs behind a real atmosphere: stars, city glow.
    Backdrop,
    /// Lighting and reflections. Light in a city has bounced off a lot of grey
    /// concrete, so it carries less colour than the sky it came from.
    Light,
}

/// The city as seen from above one of its crossings: what glass and puddles mirror
/// where nothing better is known, and what light the streets get back from the walls.
pub struct Panorama {
    world: BoxWorld,
    solids: Vec<Solid>,
    from: Vec3,
}

/// Light on the city, in units of the sky's own brightness.
#[derive(Clone, Copy)]
pub struct Daylight {
    pub sun: Vec3,
    pub lamps: f32,
    /// Share of windows with a light on.
    pub lit: f32,
}

impl Panorama {
    pub fn new(city: &City) -> Self {
        // Far scenery counts too, although nobody can bump into it.
        let solids: Vec<Solid> = city.solids.iter().filter(|s| s.collides() || s.surface.is_facade()).map(|s| Solid { role: Role::Building, ..*s }).collect();
        let world = BoxWorld::new(&solids);
        // Somewhere open, half way up the houses.
        let from = (0..400)
            .map(|k| {
                let a = k as f32 * 2.4;
                Vec3::new(a.cos(), 0.0, a.sin()) * (60.0 + k as f32 * 0.9) + Vec3::Y * 72.0
            })
            .max_by_key(|p| {
                let free = (0..16).map(|i| i as f32 / 16.0 * TAU).map(|a| world.cast_ray(*p, Vec3::new(a.cos(), 0.0, a.sin()), 60.0).map_or(60.0, |h| h.dist)).fold(60.0f32, f32::min);
                (free * 100.0) as i32
            })
            .unwrap();
        Self { world, solids, from }
    }

    /// Colour of whatever stands that way; nothing means sky.
    fn look(&self, d: Vec3, sky: &SkyLook, day: Daylight) -> Option<Vec3> {
        let (i, h) = self.world.pick(self.from, d, 1500.0)?;
        let s = &self.solids[i];
        let paint = match s.surface {
            Surface::FacadeBrick => Vec3::new(0.34, 0.20, 0.15),
            Surface::FacadeGlass => Vec3::new(0.13, 0.17, 0.20),
            Surface::White | Surface::RoofLight => Vec3::splat(0.55),
            Surface::RoofDark | Surface::Asphalt => Vec3::splat(0.10),
            Surface::Grass => Vec3::new(0.10, 0.20, 0.07),
            _ => Vec3::splat(0.40),
        };
        let facade = s.surface.is_facade() && h.normal.y.abs() < 0.5;
        let along = if h.normal.x.abs() > h.normal.z.abs() { h.point.z } else { h.point.x };
        let (u, v) = (along / 3.2, h.point.y / 3.5);
        let (fu, fv) = (u.rem_euclid(1.0), v.rem_euclid(1.0));
        let glass = facade && if s.surface == Surface::FacadeGlass { fu > 0.06 && fv > 0.10 } else { fu > 0.22 && fu < 0.80 && fv > 0.28 && fv < 0.78 };
        let sunny = h.normal.dot(sky.sun_dir).max(0.0) * if self.world.cast_ray(h.point + h.normal * 0.05, sky.sun_dir, 900.0).is_none() { 1.0 } else { 0.0 };
        let around = sky.horizon.lerp(sky.zenith, 0.35) * (0.30 + 0.25 * h.normal.y);
        let mut c = paint * (day.sun * sunny + around);
        if glass {
            // Panes show the sky they face, darkly, and some a lamp.
            let r = d - h.normal * 2.0 * d.dot(h.normal);
            c = c * 0.25 + sky.horizon.lerp(sky.zenith, r.y.max(0.0).powf(0.48)) * 0.22;
            let pick = Rng::new((u.floor() as i64 as u64).wrapping_mul(73_856_093) ^ (v.floor() as i64 as u64).wrapping_mul(19_349_663) ^ i as u64).range(0.0, 1.0);
            if pick < day.lit {
                c += Vec3::new(1.0, 0.74, 0.44) * day.lamps * (0.4 + pick / day.lit.max(0.01));
            }
        }
        Some(c.lerp(sky.horizon, 1.0 - (-h.dist / 900.0).exp()))
    }
}

/// Half-float cubemap. With a panorama the city stands in front of the sky.
pub fn sky_cubemap(look: &SkyLook, size: usize, purpose: Use, city: Option<(&Panorama, Daylight)>) -> Image {
    let full = purpose != Use::Backdrop;
    let noise = Noise::new(64, 77);
    let shade = |d: Vec3| -> Vec3 {
        let up = d.y;
        let mut c = if up >= 0.0 {
            look.horizon.lerp(look.zenith, up.powf(0.48))
        } else {
            look.horizon.lerp(look.below, (-up * 7.0).min(1.0))
        };
        let s = d.dot(look.sun_dir).max(0.0);
        if full {
            c += look.sun * look.halo.x * s.powf(look.halo.y);
            c += look.sun * look.halo.x * 0.35 * s.powf(look.halo.y * 0.18) * (1.0 - up.abs()).max(0.0);
        } else {
            c = Vec3::ZERO;
        }
        c += look.city_glow * (1.0 - up.abs()).max(0.0).powf(7.0);
        if up > 0.02 {
            // Clouds on a plane overhead, thinning toward the horizon. Only light needs
            // them: those to look at are volumes, see `clouds.rs`.
            let p = Vec2::new(d.x, d.z) / (up + 0.12) * 1.7;
            let mut f = 0.0;
            let (mut a, mut q) = (0.5, p + 40.0);
            for _ in 0..5 {
                f += a * noise.at(q.x, q.y);
                a *= 0.5;
                q = q * 2.03 + 7.3;
            }
            let m = ((f - (1.0 - look.cover)) / 0.26).clamp(0.0, 1.0);
            let m = if purpose == Use::Light { m * m * (3.0 - 2.0 * m) * ((up - 0.02) * 6.0).min(1.0) } else { 0.0 };
            let lit = look.cloud * (0.72 + 0.5 * (1.0 - m)) + look.sun * 0.25 * s.powf(6.0);
            c = c.lerp(lit, m * 0.85);
            if look.stars > 0.0 {
                c += star(d) * look.stars * (1.0 - m) * (up * 4.0).min(1.0);
            }
        }
        // Sun or moon disc, soft enough not to alias.
        if purpose == Use::Painted {
            c += look.sun * 14.0 * ((s - 0.99965) / 0.0002).clamp(0.0, 1.0);
        }
        if let Some(wall) = city.and_then(|(p, day)| p.look(d, look, day)) {
            c = wall;
        }
        if purpose == Use::Light {
            let grey = c.dot(Vec3::new(0.2126, 0.7152, 0.0722));
            c = c.lerp(Vec3::new(1.05, 1.0, 0.95) * grey, if city.is_some() { 0.34 } else { 0.40 });
        }
        c
    };
    // Which way each texel looks. Cubemaps are left-handed: what the shader looks up
    // along +z belongs to -z in the world.
    let row = |face: usize, y: usize| {
        let mut data = Vec::with_capacity(size * 8);
            for x in 0..size {
                let u = (x as f32 + 0.5) / size as f32 * 2.0 - 1.0;
                let v = (y as f32 + 0.5) / size as f32 * 2.0 - 1.0;
                let d = match face {
                    0 => Vec3::new(1.0, -v, -u),
                    1 => Vec3::new(-1.0, -v, u),
                    2 => Vec3::new(u, 1.0, v),
                    3 => Vec3::new(u, -1.0, -v),
                    4 => Vec3::new(u, -v, 1.0),
                    _ => Vec3::new(-u, -v, -1.0),
                };
                let c = shade((d * Vec3::new(1.0, 1.0, -1.0)).normalize());
                for v in [c.x, c.y, c.z, 1.0] {
                    data.extend(half(v).to_le_bytes());
                }
            }
        data
    };
    let mut lines = vec![Vec::new(); size * 6];
    std::thread::scope(|s| {
        let each = lines.len().div_ceil(if city.is_some() { 6 } else { 1 });
        for (k, some) in lines.chunks_mut(each).enumerate() {
            let row = &row;
            s.spawn(move || {
                for (i, l) in some.iter_mut().enumerate() {
                    let n = k * each + i;
                    *l = row(n / size, n % size);
                }
            });
        }
    });
    let data = lines.concat();
    let size = Extent3d { width: size as u32, height: size as u32, depth_or_array_layers: 6 };
    let mut img = Image::new(size, TextureDimension::D2, data, TextureFormat::Rgba16Float, RenderAssetUsages::RENDER_WORLD);
    img.texture_view_descriptor = Some(TextureViewDescriptor { dimension: Some(TextureViewDimension::Cube), ..default() });
    img
}

/// Light of the star nearest to a direction: few bright ones, many faint, all round.
fn star(d: Vec3) -> Vec3 {
    const CELLS: f32 = 74.0;
    let cell = (d * CELLS).floor();
    let mut r = Rng::new((cell.x as i64 as u64).wrapping_mul(73_856_093) ^ (cell.y as i64 as u64).wrapping_mul(19_349_663) ^ (cell.z as i64 as u64).wrapping_mul(83_492_791));
    if r.range(0.0, 1.0) > 0.055 {
        return Vec3::ZERO;
    }
    let at = (cell + Vec3::new(r.range(0.25, 0.75), r.range(0.25, 0.75), r.range(0.25, 0.75))) / CELLS;
    // On the cell's edge towards the sky, wherever in it the star was put.
    let off = at.normalize().distance(d) * 1100.0;
    let size = r.range(0.0, 1.0).powi(6);
    Vec3::new(1.0, 0.94, 0.86).lerp(Vec3::new(0.78, 0.88, 1.0), r.range(0.0, 1.0)) * (0.35 + 3.2 * size) * (-off * off / (0.8 + 0.7 * size)).exp()
}

/// f32 to IEEE half, for non-negative values.
fn half(v: f32) -> u16 {
    let v = v.clamp(0.0, 65000.0);
    if v < 6.2e-5 {
        return (v / 5.960_464_5e-8) as u16;
    }
    let bits = v.to_bits();
    let exp = ((bits >> 23) & 0xFF) as i32 - 127 + 15;
    ((exp as u16) << 10) | ((bits >> 13) & 0x3FF) as u16
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Brightness of a cubemap the way the shader reads it, along a world direction.
    fn read(img: &Image, d: Vec3) -> f32 {
        let d = d * Vec3::new(1.0, 1.0, -1.0);
        let a = d.abs();
        let (face, u, v) = if a.x >= a.y && a.x >= a.z {
            if d.x > 0.0 { (0, -d.z / a.x, -d.y / a.x) } else { (1, d.z / a.x, -d.y / a.x) }
        } else if a.y >= a.z {
            if d.y > 0.0 { (2, d.x / a.y, d.z / a.y) } else { (3, d.x / a.y, -d.z / a.y) }
        } else if d.z > 0.0 {
            (4, d.x / a.z, -d.y / a.z)
        } else {
            (5, -d.x / a.z, -d.y / a.z)
        };
        let n = img.texture_descriptor.size.width as usize;
        let at = |t: f32| (((t * 0.5 + 0.5) * n as f32) as usize).min(n - 1);
        let i = (face * n * n + at(v) * n + at(u)) * 8;
        let h = u16::from_le_bytes([img.data.as_ref().unwrap()[i + 2], img.data.as_ref().unwrap()[i + 3]]);
        f32::from_bits((((h >> 10) as u32 + 112) << 23) | ((h as u32 & 0x3FF) << 13))
    }

    #[test]
    fn the_painted_sun_stands_where_its_light_comes_from() {
        for sun in [Vec3::new(0.3, 0.2, -0.9), Vec3::new(-0.8, 0.3, 0.4), Vec3::new(0.5, 0.7, 0.5)] {
            let sun = sun.normalize();
            let look = SkyLook {
                zenith: Vec3::splat(0.1),
                horizon: Vec3::splat(0.2),
                below: Vec3::splat(0.1),
                sun_dir: sun,
                sun: Vec3::ONE,
                halo: Vec2::new(1.0, 30.0),
                cloud: Vec3::ONE,
                cover: 0.0,
                stars: 0.0,
                city_glow: Vec3::ZERO,
            };
            let img = sky_cubemap(&look, 128, Use::Painted, None);
            let (at, mirrored) = (read(&img, sun), read(&img, sun * Vec3::new(1.0, 1.0, -1.0)));
            assert!(at > 5.0 && at > mirrored * 5.0, "{sun}: {at} there, {mirrored} opposite");
        }
    }

    #[test]
    fn half_floats() {
        assert_eq!(super::half(1.0), 0x3C00);
        assert_eq!(super::half(0.5), 0x3800);
        assert_eq!(super::half(2.0), 0x4000);
        assert_eq!(super::half(0.0), 0);
    }
}
