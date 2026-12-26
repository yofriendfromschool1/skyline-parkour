//! The skies: painted cubemaps of gradient, clouds, stars and city glow.

use crate::textures::Noise;
use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension};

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
    /// Only what belongs behind a real atmosphere: clouds, stars, city glow.
    Backdrop,
    /// Lighting and reflections. Light in a city has bounced off a lot of grey
    /// concrete, so it carries less colour than the sky it came from.
    Light,
}

/// Half-float cubemap.
pub fn sky_cubemap(look: &SkyLook, size: usize, purpose: Use) -> Image {
    let full = purpose != Use::Backdrop;
    let noise = Noise::new(64, 77);
    let hash = Noise::new(256, 78);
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
            // Clouds on a plane overhead, thinning toward the horizon.
            let p = Vec2::new(d.x, d.z) / (up + 0.12) * 1.7;
            let mut f = 0.0;
            let (mut a, mut q) = (0.5, p + 40.0);
            for _ in 0..5 {
                f += a * noise.at(q.x, q.y);
                a *= 0.5;
                q = q * 2.03 + 7.3;
            }
            let m = ((f - (1.0 - look.cover)) / 0.26).clamp(0.0, 1.0);
            let m = m * m * (3.0 - 2.0 * m) * ((up - 0.02) * 6.0).min(1.0);
            let lit = look.cloud * (0.72 + 0.5 * (1.0 - m)) + look.sun * 0.25 * s.powf(6.0);
            c = c.lerp(lit, m * 0.85);
            if look.stars > 0.0 {
                let g = d * 520.0;
                let h = hash.at((g.x + g.y * 7.1).floor(), (g.z + g.y * 3.7).floor());
                if h > 0.9965 {
                    c += Vec3::splat(look.stars * (h - 0.9965) * 900.0) * (1.0 - m) * up.min(0.6);
                }
            }
        }
        // Sun or moon disc, soft enough not to alias.
        if purpose == Use::Painted {
            c += look.sun * 14.0 * ((s - 0.99965) / 0.0002).clamp(0.0, 1.0);
        }
        if purpose == Use::Light {
            let grey = c.dot(Vec3::new(0.2126, 0.7152, 0.0722));
            c = c.lerp(Vec3::new(1.05, 1.0, 0.95) * grey, 0.52);
        }
        c
    };
    let mut data = Vec::with_capacity(size * size * 6 * 8);
    for face in 0..6 {
        for y in 0..size {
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
                let c = shade(d.normalize());
                for v in [c.x, c.y, c.z, 1.0] {
                    data.extend(half(v).to_le_bytes());
                }
            }
        }
    }
    let size = Extent3d { width: size as u32, height: size as u32, depth_or_array_layers: 6 };
    let mut img = Image::new(size, TextureDimension::D2, data, TextureFormat::Rgba16Float, RenderAssetUsages::RENDER_WORLD);
    img.texture_view_descriptor = Some(TextureViewDescriptor { dimension: Some(TextureViewDimension::Cube), ..default() });
    img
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
    #[test]
    fn half_floats() {
        assert_eq!(super::half(1.0), 0x3C00);
        assert_eq!(super::half(0.5), 0x3800);
        assert_eq!(super::half(2.0), 0x4000);
        assert_eq!(super::half(0.0), 0);
    }
}
