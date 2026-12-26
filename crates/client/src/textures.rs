//! Every texture in the game, generated at startup from noise and arithmetic.

use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension};
use shared::rng::Rng;

/// Windows per facade texture tile, and the tile's size in metres.
pub const CELLS: usize = 8;
pub const FACADE_M: Vec2 = Vec2::new(25.6, 28.0);

#[derive(Clone)]
pub struct Tex {
    n: usize,
    px: Vec<[f32; 4]>,
}

impl Tex {
    fn new(n: usize, f: impl Fn(usize, usize) -> [f32; 4]) -> Self {
        Self { n, px: (0..n * n).map(|i| f(i % n, i / n)).collect() }
    }

    /// Upload with a full mip chain, so distant facades do not shimmer.
    fn image(&self, srgb: bool) -> Image {
        let mut data = Vec::new();
        let (mut n, mut px, mut mips) = (self.n, self.px.clone(), 0);
        loop {
            mips += 1;
            for p in &px {
                for (c, v) in p.iter().enumerate() {
                    let v = if srgb && c < 3 { v.max(0.0).powf(1.0 / 2.2) } else { *v };
                    data.push((v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
                }
            }
            if n == 1 {
                break;
            }
            let h = n / 2;
            px = (0..h * h)
                .map(|i| {
                    let (x, y) = (i % h * 2, i / h * 2);
                    let mut s = [0.0; 4];
                    for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                        for c in 0..4 {
                            s[c] += px[(y + dy) * n + x + dx][c] * 0.25;
                        }
                    }
                    s
                })
                .collect();
            n = h;
        }
        let format = if srgb { TextureFormat::Rgba8UnormSrgb } else { TextureFormat::Rgba8Unorm };
        let size = Extent3d { width: self.n as u32, height: self.n as u32, depth_or_array_layers: 1 };
        let mut img = Image::new_uninit(size, TextureDimension::D2, format, RenderAssetUsages::RENDER_WORLD);
        img.data = Some(data);
        img.texture_descriptor.mip_level_count = mips;
        img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
            address_mode_u: ImageAddressMode::Repeat,
            address_mode_v: ImageAddressMode::Repeat,
            mag_filter: ImageFilterMode::Linear,
            min_filter: ImageFilterMode::Linear,
            mipmap_filter: ImageFilterMode::Linear,
            anisotropy_clamp: 16,
            ..default()
        });
        img
    }
}

/// Tiling value noise.
struct Noise {
    n: usize,
    v: Vec<f32>,
}

impl Noise {
    fn new(n: usize, seed: u64) -> Self {
        let mut r = Rng::new(seed);
        Self { n, v: (0..n * n).map(|_| r.f()).collect() }
    }
    fn at(&self, x: f32, y: f32) -> f32 {
        let (x, y) = (x.rem_euclid(self.n as f32), y.rem_euclid(self.n as f32));
        let (i, j) = (x as usize % self.n, y as usize % self.n);
        let (fx, fy) = (x.fract(), y.fract());
        let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
        let g = |a: usize, b: usize| self.v[(b % self.n) * self.n + a % self.n];
        let top = g(i, j) + (g(i + 1, j) - g(i, j)) * sx;
        let low = g(i, j + 1) + (g(i + 1, j + 1) - g(i, j + 1)) * sx;
        top + (low - top) * sy
    }
    /// Four octaves over a tile of `size` pixels, tiling seamlessly.
    fn fbm(&self, x: usize, y: usize, size: usize, base: f32) -> f32 {
        let (u, v) = (x as f32 / size as f32, y as f32 / size as f32);
        let (mut s, mut a, mut f) = (0.0, 0.5, base);
        for _ in 0..4 {
            s += a * self.at(u * f, v * f);
            a *= 0.5;
            f *= 2.0;
        }
        s / 0.9375
    }
}

pub struct SurfaceMaps {
    pub color: Image,
    /// Green = roughness, blue = metallic, as glTF does it.
    pub orm: Option<Image>,
    pub glow: Option<Image>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Facade {
    Concrete,
    Glass,
    Brick,
    Panel,
}

pub fn facade(kind: Facade) -> SurfaceMaps {
    const N: usize = 1024;
    let cell = N / CELLS;
    let noise = Noise::new(64, 11 + kind as u64);
    let mut r = Rng::new(900 + kind as u64);
    // Per-window variation: pane shade, lit or not, lamp colour, blind height.
    let win: Vec<[f32; 5]> = (0..CELLS * CELLS)
        .map(|_| {
            let lit = r.chance(if kind == Facade::Glass { 0.30 } else { 0.36 });
            [r.f(), if lit { r.range(0.35, 1.0) } else { 0.0 }, r.f(), r.f(), r.f()]
        })
        .collect();
    // Window rectangle inside a cell, in 0..1.
    let (x0, x1, y0, y1) = match kind {
        Facade::Concrete => (0.17, 0.83, 0.20, 0.82),
        Facade::Glass => (0.025, 0.975, 0.02, 0.98),
        Facade::Brick => (0.27, 0.73, 0.18, 0.80),
        Facade::Panel => (0.0, 1.0, 0.24, 0.76),
    };
    let wall = match kind {
        Facade::Concrete => [0.55, 0.56, 0.58],
        Facade::Glass => [0.62, 0.66, 0.70],
        Facade::Brick => [0.56, 0.30, 0.21],
        Facade::Panel => [0.74, 0.75, 0.77],
    };
    let sample = |x: usize, y: usize| {
        let (cx, cy) = (x / cell, y / cell);
        let (u, v) = ((x % cell) as f32 / cell as f32, (y % cell) as f32 / cell as f32);
        let w = win[cy * CELLS + cx];
        let grain = noise.fbm(x, y, N, 8.0);
        let inside = u > x0 && u < x1 && v > y0 && v < y1;
        // Distance to the window edge, for frames and recess shading.
        let edge = (u - x0).min(x1 - u).min(v - y0).min(y1 - v);
        if inside {
            let frame = match kind {
                Facade::Glass => edge < 0.018,
                Facade::Panel => (v - y0).min(y1 - v) < 0.03 || (u % 0.5) < 0.02,
                _ => edge < 0.035 || (u - 0.5).abs() < 0.012,
            };
            if frame {
                let f = if kind == Facade::Glass { 0.55 } else { 0.32 };
                return ([f, f, f * 1.03, 1.0], [0.0, 0.45, 0.4, 1.0], [0.0; 4]);
            }
            // Glass reflects a sky gradient; blinds and shade vary per pane.
            let sky = 1.0 - (v - y0) / (y1 - y0);
            let shade = 0.55 + 0.45 * w[0];
            let base = match kind {
                Facade::Glass => [0.10, 0.20, 0.29],
                _ => [0.07, 0.11, 0.15],
            };
            let streak = if kind == Facade::Glass { 0.10 * (((u + v * 0.6) * 5.0 + w[2] * 6.0).sin() * 0.5 + 0.5) } else { 0.0 };
            let mut c = [0.0; 3];
            for k in 0..3 {
                c[k] = base[k] * shade * (0.75 + 0.6 * sky) + streak * [0.3, 0.5, 0.6][k];
            }
            let blind = kind != Facade::Glass && w[3] > 0.55 && (v - y0) / (y1 - y0) < w[4] * 0.8;
            if blind {
                let slat = if ((v * cell as f32) as usize).is_multiple_of(5) { 0.8 } else { 1.0 };
                c = [0.52 * slat, 0.51 * slat, 0.47 * slat];
            }
            // Recess shadow along the top and left edges.
            let ao = if kind == Facade::Glass { 1.0 } else { (0.45 + ((v - y0).min(u - x0) / 0.09)).min(1.0) };
            let lamp = if w[2] < 0.62 { [1.0, 0.72, 0.38] } else if w[2] < 0.9 { [0.95, 0.90, 0.78] } else { [0.45, 0.80, 1.0] };
            // Brighter near the ceiling lamps, darker behind furniture height.
            let glow = w[1] * (0.45 + 0.55 * sky) * if blind { 0.55 } else { 1.0 };
            (
                [c[0] * ao, c[1] * ao, c[2] * ao, 1.0],
                [0.0, if blind { 0.7 } else { 0.08 }, if blind { 0.0 } else { 0.55 }, 1.0],
                [lamp[0] * glow, lamp[1] * glow, lamp[2] * glow, 1.0],
            )
        } else {
            let mut c = wall;
            let mut k = 0.88 + 0.2 * grain;
            match kind {
                Facade::Brick => {
                    // Courses of brick with mortar lines.
                    let (bw, bh) = (cell as f32 / 6.0, cell as f32 / 16.0);
                    let row = (y as f32 / bh).floor();
                    let bx = (x as f32 + if row as i32 % 2 == 0 { bw * 0.5 } else { 0.0 }) % bw;
                    let by = y as f32 % bh;
                    if bx < 1.3 || by < 1.3 {
                        c = [0.55, 0.48, 0.42];
                    } else {
                        let id = ((x as f32 + if row as i32 % 2 == 0 { bw * 0.5 } else { 0.0 }) / bw) as usize * 7 + row as usize * 13;
                        k *= 0.86 + 0.26 * noise.v[id % noise.v.len()];
                    }
                    if v >= y1 && v < y1 + 0.05 && u > x0 - 0.05 && u < x1 + 0.05 {
                        c = [0.82, 0.80, 0.76];
                    }
                }
                Facade::Concrete => {
                    // Formwork seams.
                    if v < 0.012 || u < 0.010 {
                        k *= 0.72;
                    }
                }
                Facade::Panel => {
                    if v < 0.012 || (v - 0.88).abs() < 0.008 {
                        k *= 0.78;
                    }
                }
                Facade::Glass => k *= 0.9,
            }
            // Streaks of grime under sills.
            if v > y1 && kind != Facade::Glass {
                k *= 0.93 + 0.07 * noise.at(x as f32 * 0.25, 3.0);
            }
            ([c[0] * k, c[1] * k, c[2] * k, 1.0], [0.0, 0.82, 0.0, 1.0], [0.0; 4])
        }
    };
    SurfaceMaps {
        color: Tex::new(N, |x, y| sample(x, y).0).image(true),
        orm: Some(Tex::new(N, |x, y| sample(x, y).1).image(false)),
        glow: Some(Tex::new(N, |x, y| sample(x, y).2).image(true)),
    }
}

/// Clean painted or concrete surface: fine grain and faint panel seams. Neutral,
/// so vertex colours decide the hue.
pub fn paint() -> SurfaceMaps {
    const N: usize = 512;
    let n = Noise::new(64, 41);
    SurfaceMaps {
        color: Tex::new(N, |x, y| {
            let g = 0.90 + 0.12 * n.fbm(x, y, N, 10.0);
            let seam = if x % 256 < 2 || y % 256 < 2 { 0.90 } else { 1.0 };
            [g * seam, g * seam, g * seam, 1.0]
        })
        .image(true),
        orm: None,
        glow: None,
    }
}

pub fn metal() -> SurfaceMaps {
    const N: usize = 256;
    let n = Noise::new(64, 43);
    SurfaceMaps {
        color: Tex::new(N, |x, y| {
            let brushed = 0.86 + 0.14 * n.at(x as f32 * 0.03, y as f32 * 0.9);
            let rib = if y % 64 < 3 { 0.72 } else { 1.0 };
            let v = brushed * rib;
            [v, v, v, 1.0]
        })
        .image(true),
        orm: None,
        glow: None,
    }
}

pub fn roof(dark: bool) -> SurfaceMaps {
    const N: usize = 512;
    let n = Noise::new(64, if dark { 47 } else { 48 });
    SurfaceMaps {
        color: Tex::new(N, |x, y| {
            let g = n.fbm(x, y, N, 12.0);
            let speck = n.v[(x * 31 + y * 17) % n.v.len()];
            if dark {
                // Bitumen sheets with overlapping seams.
                let seam = if y % 128 < 3 { 0.75 } else { 1.0 };
                let v = (0.23 + 0.10 * g + 0.03 * speck) * seam;
                [v, v * 1.01, v * 1.05, 1.0]
            } else {
                // Pale pavers.
                let joint = if x % 128 < 3 || y % 128 < 3 { 0.74 } else { 1.0 };
                let tile = 0.96 + 0.06 * n.v[(x / 128 + y / 128 * 4) % 16];
                let v = (0.43 + 0.12 * g + 0.03 * speck) * joint * tile;
                [v, v * 0.995, v * 0.97, 1.0]
            }
        })
        .image(true),
        orm: None,
        glow: None,
    }
}

pub fn ground(sidewalk: bool) -> SurfaceMaps {
    const N: usize = 512;
    let n = Noise::new(64, if sidewalk { 53 } else { 54 });
    SurfaceMaps {
        color: Tex::new(N, |x, y| {
            let g = n.fbm(x, y, N, 14.0);
            let speck = n.v[(x * 13 + y * 29) % n.v.len()];
            if sidewalk {
                let joint = if x % 64 < 2 || y % 64 < 2 { 0.78 } else { 1.0 };
                let v = (0.48 + 0.12 * g) * joint;
                [v, v, v * 0.98, 1.0]
            } else {
                let v = 0.12 + 0.06 * g + 0.04 * speck;
                [v, v, v * 1.06, 1.0]
            }
        })
        .image(true),
        orm: None,
        glow: None,
    }
}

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

/// Half-float cubemap: used both as the visible sky and to light the scene.
pub fn sky_cubemap(look: &SkyLook, size: usize) -> Image {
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
        c += look.sun * look.halo.x * s.powf(look.halo.y);
        c += look.sun * look.halo.x * 0.35 * s.powf(look.halo.y * 0.18) * (1.0 - up.abs()).max(0.0);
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
        c += look.sun * 14.0 * ((s - 0.99965) / 0.0002).clamp(0.0, 1.0);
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
