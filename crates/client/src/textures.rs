//! Every surface texture in the game: albedo, normal, roughness, metal, ambient
//! occlusion and glow, computed from noise and arithmetic at startup.
//!
//! A surface is a function from a point on a tile to a [`Texel`]. Normal maps come
//! from the heights, so relief, colour and wear always line up.

use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use shared::rng::Rng;
use std::path::{Path, PathBuf};

/// Bump when any surface changes, so old cache files are ignored.
const VERSION: u32 = 15;

/// Windows per facade tile, and the tile's size in metres.
pub const CELLS: usize = 8;
pub const FACADE_M: Vec2 = Vec2::new(25.6, 28.0);

/// Billboards in the sign atlas, four across by four down.
pub const SIGNS: usize = 16;

#[derive(Clone, Copy)]
struct Texel {
    color: [f32; 3],
    rough: f32,
    metal: f32,
    ao: f32,
    /// Metres above the surface.
    height: f32,
    glow: [f32; 3],
    /// 1 where a window looks into a room.
    window: f32,
}

impl Default for Texel {
    fn default() -> Self {
        Self { color: [0.5; 3], rough: 0.8, metal: 0.0, ao: 1.0, height: 0.0, glow: [0.0; 3], window: 0.0 }
    }
}

/// Finished maps with full mip chains.
pub struct SurfaceMaps {
    pub color: Image,
    pub normal: Image,
    /// Red = occlusion, green = roughness, blue = metal, alpha = window mask.
    pub orm: Image,
    pub glow: Option<Image>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Concrete,
    Glass,
    Brick,
    Panel,
    Paint,
    Cue,
    Steel,
    Duct,
    RoofLight,
    RoofDark,
    Asphalt,
    Sidewalk,
    Grass,
    Mat,
    Skylight,
    Solar,
    Signs,
    /// Bare floors and columns.
    Frame,
    /// Containers: eight rows, one long side and five ends in each.
    Crates,
    /// Mesh with holes in it.
    Net,
    /// Names of the districts, two across.
    Plates,
    /// Indoors: painted walls, slabs of polished stone, boards, and tiles of carpet. All pale,
    /// for the colour comes from whatever wears them.
    Plaster,
    Marble,
    Wood,
    Carpet,
}

/// Size of one container's long side and end, metres.
pub const CRATE: Vec3 = Vec3::new(12.2, 2.59, 2.44);

impl Kind {
    pub fn is_facade(self) -> bool {
        matches!(self, Self::Concrete | Self::Glass | Self::Brick | Self::Panel | Self::Frame)
    }

    /// Metres covered by one repeat.
    pub fn tile(self) -> Vec2 {
        match self {
            k if k.is_facade() => FACADE_M,
            Self::Paint => Vec2::splat(5.0),
            Self::Cue => Vec2::splat(2.0),
            Self::Steel | Self::Duct => Vec2::splat(2.0),
            Self::RoofLight | Self::RoofDark => Vec2::splat(4.8),
            Self::Asphalt => Vec2::splat(8.0),
            Self::Sidewalk => Vec2::splat(5.4),
            Self::Grass | Self::Mat => Vec2::splat(2.0),
            Self::Skylight => Vec2::splat(2.4),
            Self::Solar => Vec2::splat(0.96),
            Self::Crates => Vec2::new(CRATE.x * 2.0, CRATE.y * 8.0),
            Self::Net => Vec2::splat(0.64),
            Self::Plaster => Vec2::splat(3.0),
            Self::Marble => Vec2::splat(3.6),
            Self::Wood => Vec2::splat(2.88),
            Self::Carpet => Vec2::splat(2.0),
            _ => Vec2::new(16.0, 16.0),
        }
    }

    fn glows(self) -> bool {
        self.is_facade() || matches!(self, Self::Skylight | Self::Signs | Self::Plates)
    }
}

/// Tiling value noise.
pub struct Noise {
    n: usize,
    v: Vec<f32>,
}

impl Noise {
    pub fn new(n: usize, seed: u64) -> Self {
        let mut r = Rng::new(seed);
        Self { n, v: (0..n * n).map(|_| r.f()).collect() }
    }
    /// One repeatable random number per integer pair.
    fn cell(&self, x: i32, y: i32) -> f32 {
        let n = self.n as i32;
        self.v[(y.rem_euclid(n) * n + x.rem_euclid(n)) as usize]
    }
    pub fn at(&self, x: f32, y: f32) -> f32 {
        self.tile(x, y, self.n, self.n)
    }
    /// Smooth noise that repeats after `px` by `py` cells.
    fn tile(&self, x: f32, y: f32, px: usize, py: usize) -> f32 {
        let (x, y) = (x.rem_euclid(px as f32), y.rem_euclid(py as f32));
        let (i, j) = (x as usize, y as usize);
        let (fx, fy) = (x.fract(), y.fract());
        let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
        let g = |a: usize, b: usize| self.v[(b % py % self.n) * self.n + a % px % self.n];
        let top = g(i, j) + (g(i + 1, j) - g(i, j)) * sx;
        let low = g(i, j + 1) + (g(i + 1, j + 1) - g(i, j + 1)) * sx;
        top + (low - top) * sy
    }
    /// Four octaves over a tile, with `base` cells across; tiles seamlessly.
    fn fbm(&self, u: f32, v: f32, base: f32) -> f32 {
        let (mut s, mut a, mut f) = (0.0, 0.5, base);
        for _ in 0..4 {
            s += a * self.tile(u * f, v * f, f as usize, f as usize);
            a *= 0.5;
            f *= 2.0;
        }
        s / 0.9375
    }
}


fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix3(a: [f32; 3], b: [f32; 3], k: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k, a[2] + (b[2] - a[2]) * k]
}

fn mul3(a: [f32; 3], k: f32) -> [f32; 3] {
    [a[0] * k, a[1] * k, a[2] * k]
}

/// Distance to the nearest line of a grid with spacing `s`, in the same units.
fn grid(x: f32, s: f32) -> f32 {
    let f = x.rem_euclid(s);
    f.min(s - f)
}

/// Random but fixed facts about one window.
struct Window {
    shade: f32,
    lit: f32,
    lamp: [f32; 3],
    tilt: [f32; 2],
}

struct Painter {
    kind: Kind,
    noise: Noise,
    fine: Noise,
    windows: Vec<Window>,
}

impl Painter {
    fn new(kind: Kind) -> Self {
        let mut r = Rng::new(900 + kind as u64);
        let share = match kind {
            Kind::Glass => 0.30,
            Kind::Panel => 0.42,
            Kind::Frame => 0.10,
            _ => 0.36,
        };
        let windows = (0..CELLS * CELLS)
            .map(|_| {
                let hue = r.f();
                Window {
                    shade: r.f(),
                    lit: if r.chance(share) { r.range(0.45, 1.0) } else { 0.0 },
                    // Mostly warm homes, some neutral offices, the odd screen-lit room.
                    lamp: if hue < 0.55 { [1.0, 0.66, 0.34] } else if hue < 0.90 { [1.0, 0.88, 0.72] } else { [0.42, 0.72, 1.0] },
                    tilt: [r.range(-1.0, 1.0), r.range(-1.0, 1.0)],
                }
            })
            .collect();
        Self { kind, noise: Noise::new(64, 11 + kind as u64), fine: Noise::new(256, 90 + kind as u64), windows }
    }

    /// `u`, `v` across the tile, v downward.
    fn at(&self, u: f32, v: f32) -> Texel {
        match self.kind {
            k if k.is_facade() => self.facade(u, v),
            Kind::Paint => self.paint(u, v),
            Kind::Cue => self.cue(u, v),
            Kind::Steel => self.steel(u, v),
            Kind::Duct => self.duct(u, v),
            Kind::RoofLight => self.poured(u, v),
            Kind::RoofDark => self.gravel(u, v),
            Kind::Asphalt => self.asphalt(u, v),
            Kind::Sidewalk => self.sidewalk(u, v),
            Kind::Grass => self.grass(u, v),
            Kind::Mat => self.mat(u, v),
            Kind::Skylight => self.skylight(u, v),
            Kind::Solar => self.solar(u, v),
            Kind::Crates => self.crates(u, v),
            Kind::Net => self.net(u, v),
            Kind::Plates => plate(u, v),
            Kind::Plaster => self.plaster(u, v),
            Kind::Marble => self.marble(u, v),
            Kind::Wood => self.wood(u, v),
            Kind::Carpet => self.carpet(u, v),
            _ => sign(u, v),
        }
    }

    // --- facades -------------------------------------------------------------------

    fn facade(&self, u: f32, v: f32) -> Texel {
        let n = CELLS as f32;
        let (cx, cy) = (((u * n) as usize).min(CELLS - 1), ((v * n) as usize).min(CELLS - 1));
        // Metres from the top left of the cell.
        let (cw, ch) = (FACADE_M.x / n, FACADE_M.y / n);
        let (x, y) = ((u * n - cx as f32) * cw, (v * n - cy as f32) * ch);
        let w = &self.windows[cy * CELLS + cx];
        let grain = self.noise.fbm(u, v, 16.0);
        let speck = self.fine.fbm(u, v, 256.0);
        match self.kind {
            Kind::Glass => self.curtain_wall(x, y, cw, w, grain),
            Kind::Brick => self.brick(x, y, cw, ch, (cx, cy), w, grain, speck),
            Kind::Panel => self.ribbon(x, y, cw, ch, (cx, cy), w, grain),
            Kind::Frame => self.frame(x, y, cw, ch, (cx, cy), w, grain, speck),
            _ => self.cast_concrete(x, y, cw, ch, w, grain, speck),
        }
    }

    /// Glass pane at `(px, py)` in 0..1, set back by `depth` metres.
    fn pane(&self, w: &Window, px: f32, py: f32, depth: f32, tint: [f32; 3], salt: f32) -> Texel {
        let shade = 0.75 + 0.5 * w.shade;
        // No two panes hang perfectly true, which is what makes glass towers glitter.
        let tilt = (px - 0.5) * w.tilt[0] + (py - 0.5) * (w.tilt[1] + salt);
        let k = w.lit * 0.62;
        Texel {
            color: mul3(tint, shade),
            rough: 0.045,
            metal: 0.0,
            ao: 1.0,
            height: -depth + tilt * 0.0045,
            glow: mul3(w.lamp, k * (0.85 + 0.3 * (1.0 - py))),
            window: 1.0,
        }
    }

    fn curtain_wall(&self, x: f32, y: f32, cw: f32, w: &Window, grain: f32) -> Texel {
        let half = cw * 0.5;
        // Mullions every 1.6 m, transoms at the slab.
        let (top, bottom) = (0.10, 2.78);
        let dx = grid(x, half);
        let dy = (y - top).abs().min((y - bottom).abs());
        let bar = 0.034;
        if dx < bar || dy < 0.028 {
            let e = (1.0 - (dx / bar).min(dy / 0.028)).clamp(0.0, 1.0);
            return Texel {
                color: mul3([0.60, 0.62, 0.64], 0.92 + 0.12 * grain),
                rough: 0.34 + 0.12 * grain,
                metal: 0.85,
                height: 0.055 * smooth(0.0, 0.4, e),
                ..default()
            };
        }
        let ao = smooth(bar, bar + 0.11, dx).min(smooth(0.028, 0.13, dy)) * 0.45 + 0.55;
        if y > top && y < bottom {
            let px = (x % half) / half;
            let mut t = self.pane(w, px, (y - top) / (bottom - top), 0.0, [0.030, 0.062, 0.080], if x > half { 0.7 } else { -0.4 });
            t.ao = ao;
            t
        } else {
            // Back-painted spandrel hides the floor slab.
            Texel { color: mul3([0.070, 0.105, 0.130], 0.85 + 0.35 * w.shade), rough: 0.16, metal: 0.25, ao, height: 0.004, ..default() }
        }
    }

    fn cast_concrete(&self, x: f32, y: f32, cw: f32, ch: f32, w: &Window, grain: f32, speck: f32) -> Texel {
        let (x0, x1, y0, y1) = (0.56, 2.64, 0.70, 2.80);
        let edge = (x - x0).min(x1 - x).min(y - y0).min(y1 - y);
        if edge > 0.0 {
            let frame = edge < 0.055 || (x - (x0 + x1) * 0.5).abs() < 0.024 || (y - 1.18).abs() < 0.018 && y < 1.3;
            if frame {
                return Texel { color: [0.075, 0.080, 0.088], rough: 0.42, metal: 0.6, ao: 0.75, height: -0.10, ..default() };
            }
            let mut t = self.pane(w, (x - x0) / (x1 - x0), (y - y0) / (y1 - y0), 0.13, [0.030, 0.045, 0.055], 0.0);
            t.ao = 0.55 + 0.45 * smooth(0.05, 0.32, edge.min((y - y0) * 0.7));
            return t;
        }
        // Board-marked concrete, cast in cell-sized panels.
        let board = (grid(y + 0.03, 0.29) / 0.012).min(1.0);
        let seam = grid(x, cw).min(grid(y, ch));
        let groove = smooth(0.010, 0.022, seam);
        let tie = [(0.30, 0.36), (cw - 0.30, 0.36), (0.30, 3.15), (cw - 0.30, 3.15)]
            .iter()
            .map(|p| Vec2::new(x - p.0, y - p.1).length())
            .fold(f32::MAX, f32::min);
        let hole = smooth(0.018, 0.028, tie);
        // Sill: a projecting ledge, with rain streaks below it.
        let sill = y > y1 && y < y1 + 0.085 && x > x0 - 0.10 && x < x1 + 0.10;
        let streak = if y > y1 && x > x0 && x < x1 { self.noise.at(x * 9.0, 7.0) * (1.0 - (y - y1) / (ch - y1)).max(0.0) } else { 0.0 };
        let reveal = smooth(0.0, 0.03, -edge);
        let base = if sill { [0.60, 0.60, 0.585] } else { [0.485, 0.480, 0.468] };
        let k = (0.80 + 0.26 * grain + 0.10 * speck) * (1.0 - 0.26 * streak) * (0.55 + 0.45 * groove) * (0.5 + 0.5 * hole);
        Texel {
            color: mul3(base, k),
            rough: 0.80 + 0.14 * speck,
            ao: (0.6 + 0.4 * groove) * (0.7 + 0.3 * reveal),
            height: if sill { 0.045 } else { -0.10 * (1.0 - reveal) } - 0.012 * (1.0 - groove) - 0.022 * (1.0 - hole) - 0.0014 * (1.0 - board) + 0.0016 * speck,
            ..default()
        }
    }

    fn brick(&self, x: f32, y: f32, cw: f32, ch: f32, id: (usize, usize), w: &Window, grain: f32, speck: f32) -> Texel {
        let (x0, x1, y0, y1) = (0.85, 2.35, 0.66, 2.82);
        let edge = (x - x0).min(x1 - x).min(y - y0).min(y1 - y);
        if edge > 0.0 {
            // Painted timber sash: outer frame, meeting rail, one glazing bar.
            let frame = edge < 0.065 || (y - (y0 + y1) * 0.5).abs() < 0.036 || (x - (x0 + x1) * 0.5).abs() < 0.018;
            if frame {
                return Texel { color: mul3([0.70, 0.69, 0.655], 0.92 + 0.1 * speck), rough: 0.55, ao: 0.8, height: -0.07, ..default() };
            }
            let mut t = self.pane(w, (x - x0) / (x1 - x0), (y - y0) / (y1 - y0), 0.10, [0.030, 0.040, 0.045], 0.0);
            t.ao = 0.55 + 0.45 * smooth(0.06, 0.30, edge.min((y - y0) * 0.7));
            return t;
        }
        let lintel = y < y0 && y > y0 - 0.20 && x > x0 - 0.16 && x < x1 + 0.16;
        let sill = y > y1 && y < y1 + 0.09 && x > x0 - 0.09 && x < x1 + 0.09;
        if lintel || sill {
            let key = lintel && (x - cw * 0.5).abs() < 0.11;
            return Texel {
                color: mul3([0.61, 0.585, 0.54], 0.84 + 0.22 * grain),
                rough: 0.82,
                height: if sill || key { 0.050 } else { 0.028 },
                ..default()
            };
        }
        // Running bond, 48 courses to a storey.
        let (bw, bh) = (cw / 15.0, ch / 48.0);
        let row = (y / bh).floor();
        let shift = if row as i32 % 2 == 0 { 0.5 } else { 0.0 };
        let col = (x / bw + shift).floor();
        let (fx, fy) = ((x / bw + shift - col) * bw, (y / bh - row) * bh);
        let gap = fx.min(bw - fx).min(fy.min(bh - fy));
        let face = smooth(0.0035, 0.0075, gap);
        // The brick on the cell boundary continues into the next cell.
        let gx = id.0 as i32 * 15 + col as i32;
        let gx = if gx == CELLS as i32 * 15 { 0 } else { gx };
        let one = self.fine.cell(gx * 7 + 3, id.1 as i32 * 48 + row as i32);
        let other = self.fine.cell(gx + 91, (id.1 as i32 * 48 + row as i32) * 5);
        let fired = mix3([0.40, 0.155, 0.095], [0.52, 0.255, 0.165], one);
        let fired = if other > 0.93 { mul3(fired, 0.55) } else { fired };
        let mortar = [0.47, 0.435, 0.385];
        let grime = 0.80 + 0.30 * grain;
        Texel {
            color: mul3(mix3(mortar, fired, face), grime * (0.90 + 0.2 * speck)),
            rough: 0.86 + 0.08 * speck,
            ao: 0.68 + 0.32 * face,
            height: 0.0075 * face + 0.0016 * speck * face + 0.003 * (one - 0.5) * face,
            ..default()
        }
    }

    fn ribbon(&self, x: f32, y: f32, cw: f32, ch: f32, id: (usize, usize), w: &Window, grain: f32) -> Texel {
        let (y0, y1) = (0.80, 2.62);
        let third = cw / 3.0;
        if y > y0 && y < y1 {
            let edge = (y - y0).min(y1 - y);
            if grid(x, third) < 0.030 || edge < 0.045 {
                return Texel { color: [0.115, 0.122, 0.132], rough: 0.38, metal: 0.75, ao: 0.85, height: -0.035, ..default() };
            }
            let mut t = self.pane(w, (x % third) / third, (y - y0) / (y1 - y0), 0.085, [0.028, 0.048, 0.060], (x / third).floor() * 0.6 - 0.6);
            t.ao = 0.50 + 0.50 * smooth(0.04, 0.42, y - y0);
            return t;
        }
        // Metal-faced panels with open joints and a drip edge over the glass.
        let joint = grid(x, cw * 0.5).min((y - 3.08).abs()).min(grid(y, ch));
        let gap = smooth(0.006, 0.013, joint);
        let drip = y < y0 && y > y0 - 0.055;
        let panel = self.fine.cell(id.0 as i32 * 2 + (x > cw * 0.5) as i32, id.1 as i32 * 2 + (y > 3.08) as i32);
        Texel {
            color: mul3([0.735, 0.742, 0.752], (0.93 + 0.05 * panel + 0.07 * grain) * (0.35 + 0.65 * gap)),
            rough: 0.36 + 0.10 * grain,
            metal: 0.05,
            ao: 0.5 + 0.5 * gap,
            height: if drip { 0.040 } else { 0.0 } - 0.018 * (1.0 - gap),
            ..default()
        }
    }

    /// Edges of floors, columns, and between them nothing yet, or nets, boards and the first
    /// courses of a wall.
    fn frame(&self, x: f32, y: f32, cw: f32, ch: f32, id: (usize, usize), w: &Window, grain: f32, speck: f32) -> Texel {
        let slab = 0.34;
        let column = id.0.is_multiple_of(2) && x < 0.42;
        let stain = self.noise.at(x * 5.0 + id.0 as f32 * 7.0, y * 0.8 + id.1 as f32 * 3.0);
        let cast = |k: f32, high: f32| Texel { color: mul3([0.43, 0.425, 0.41], k * (0.72 + 0.30 * grain + 0.10 * speck) * (1.0 - 0.28 * stain * stain)), rough: 0.88, height: high + 0.0016 * speck, ..default() };
        if y < slab {
            // Cast in lengths, with the ends of bars and ties left in.
            let joint = smooth(0.006, 0.016, grid(x, cw));
            let bar = [0.6f32, 1.4, 2.2, 3.0].iter().map(|p| Vec2::new(x - p, y - 0.17).length()).fold(f32::MAX, f32::min);
            let rust = 1.0 - smooth(0.012, 0.05, bar);
            let mut t = cast(0.75 + 0.25 * joint, 0.02);
            t.color = mix3(t.color, [0.30, 0.12, 0.05], rust * 0.7);
            return t;
        }
        if column {
            let edge = smooth(0.0, 0.03, x.min(0.42 - x));
            return cast(0.7 + 0.3 * edge, 0.0);
        }
        let kind = self.fine.cell(id.0 as i32 * 7 + 1, id.1 as i32 * 5 + 2);
        let fall = ch - y;
        if kind < 0.07 {
            // Safety net, orange, sagging between its ties.
            let sag = 0.10 * (x * std::f32::consts::PI / 1.6).sin().abs();
            let (nx, ny) = (grid(x, 0.075), grid(y + sag, 0.075));
            let thread = nx.min(ny) < 0.014;
            let fold = 0.75 + 0.25 * (x * 9.0 + 3.0 * self.noise.at(x * 2.0, y)).sin();
            let tie = grid(x, 0.8) < 0.02 && y < slab + 0.12;
            let c = if tie { [0.6, 0.6, 0.6] } else if thread { [0.86, 0.23, 0.03] } else { [0.36, 0.10, 0.02] };
            return Texel { color: mul3(c, fold), rough: 0.7, height: -0.03 + 0.02 * fold, ..default() };
        }
        if kind < 0.13 && fall < 2.3 {
            // Boards.
            let board = (x / 0.30).floor();
            let tone = self.fine.cell(board as i32 + 11, id.1 as i32);
            let gap = smooth(0.004, 0.012, grid(x, 0.30));
            return Texel { color: mul3([0.42, 0.29, 0.17], (0.7 + 0.5 * tone) * (0.35 + 0.65 * gap)), rough: 0.85, height: -0.02 - 0.01 * (1.0 - gap), ..default() };
        }
        if kind < 0.27 && fall < 0.6 + 2.2 * w.shade {
            // Blockwork that has got this far.
            let row = (fall / 0.20).floor();
            let shift = if row as i32 % 2 == 0 { 0.0 } else { 0.20 };
            let gap = grid(fall, 0.20).min(grid(x + shift, 0.40));
            let face = smooth(0.004, 0.010, gap);
            let one = self.fine.cell(((x + shift) / 0.40) as i32 * 3 + id.0 as i32 * 8, row as i32 + id.1 as i32 * 18);
            return Texel { color: mul3(mix3([0.30, 0.29, 0.27], [0.47, 0.46, 0.44], face), 0.8 + 0.3 * one), rough: 0.92, height: -0.06 + 0.008 * face, ..default() };
        }
        // Rail along the edge: two bars and a board at the foot.
        if (fall - 1.05).abs() < 0.025 || (fall - 0.55).abs() < 0.022 || fall < 0.15 || grid(x, 1.6) < 0.022 && fall < 1.08 {
            return Texel { color: if fall < 0.15 { [0.45, 0.31, 0.17] } else { [0.75, 0.42, 0.04] }, rough: 0.6, metal: 0.0, height: 0.03, ..default() };
        }
        Texel { color: [0.02, 0.02, 0.022], rough: 0.95, ao: 0.6, height: -0.10, glow: mul3([1.0, 0.80, 0.52], w.lit), window: 1.0, ..default() }
    }

    // --- everything else ---------------------------------------------------------------

    /// A stack of containers: ribs, frames, doors at the ends, faded paint and rust.
    fn crates(&self, u: f32, v: f32) -> Texel {
        const PAINT: [[f32; 3]; 8] = [[0.36, 0.055, 0.030], [0.030, 0.090, 0.205], [0.045, 0.150, 0.085], [0.62, 0.215, 0.025], [0.44, 0.44, 0.42], [0.030, 0.205, 0.225], [0.52, 0.375, 0.080], [0.165, 0.045, 0.070]];
        let row = ((v * 8.0) as usize).min(7);
        let y = (v * 8.0 - row as f32) * CRATE.y;
        let end = u >= 0.5;
        let (x, wide, col) = if end {
            let k = (u - 0.5) * 10.0;
            ((k - k.floor()) * CRATE.z, CRATE.z, 1 + (k as usize).min(4))
        } else {
            (u * 2.0 * CRATE.x, CRATE.x, 0)
        };
        let id = self.fine.cell(col as i32 * 13 + 5, row as i32 * 11 + 3);
        let paint = PAINT[(id * 7.999) as usize];
        let edge = x.min(wide - x).min(y).min(CRATE.y - y);
        let grain = self.noise.fbm(u, v, 20.0);
        let speck = self.fine.fbm(u, v, 200.0);
        let streak = self.noise.at(x * 6.0 + col as f32 * 9.0, y * 0.5 + row as f32 * 5.0);
        let (mut high, mut shade, mut color) = (0.0, 1.0, paint);
        if edge < 0.012 {
            // The gap to the next one.
            return Texel { color: [0.012; 3], rough: 0.95, ao: 0.25, height: -0.05, ..default() };
        }
        if edge < 0.11 {
            high = 0.03;
            shade = 0.85;
            // Castings in the corners.
            if x.min(wide - x) < 0.17 && y.min(CRATE.y - y) < 0.13 {
                let hole = Vec2::new(x.min(wide - x) - 0.085, (y.min(CRATE.y - y) - 0.065) * 1.3).length() < 0.035;
                return Texel { color: if hole { [0.02; 3] } else { mul3(paint, 0.7) }, rough: 0.6, height: if hole { 0.0 } else { 0.035 }, ..default() };
            }
        } else if end {
            // Two doors with four bars and their handles.
            let mid = (x - wide * 0.5).abs();
            if mid < 0.012 {
                (high, shade) = (-0.02, 0.35);
            }
            let bar = [0.45f32, 0.95, 1.49, 1.99].iter().map(|p| (x - p).abs()).fold(f32::MAX, f32::min);
            if bar < 0.022 {
                return Texel { color: [0.48, 0.48, 0.47], rough: 0.45, metal: 0.6, height: 0.05, ..default() };
            }
            if (y - 1.45).abs() < 0.03 && (bar < 0.26) {
                return Texel { color: [0.42, 0.42, 0.41], rough: 0.5, metal: 0.6, height: 0.055, ..default() };
            }
            shade *= 0.92 + 0.08 * smooth(0.0, 0.03, grid(y, 0.62));
        } else {
            // Trapezoid ribs.
            let p = (x / 0.278).fract();
            let rib = smooth(0.0, 0.16, p) * (1.0 - smooth(0.50, 0.66, p));
            high = 0.030 * rib - 0.012;
            shade = 0.80 + 0.20 * rib;
            // Some carry the name of who sends them.
            if id > 0.30 {
                let name = ["TIDEWELL", "HALCYA", "GLIDEWAY", "SOLVARI", "ROOFLINE", "NORTHBAY"][(self.fine.cell(row as i32 * 3 + 9, 40) * 5.99) as usize];
                let h = 0.86;
                if lettering(name, x, y, (wide - text_width(name, h)) * 0.5, 0.78, h) {
                    color = mix3(paint, [0.82, 0.82, 0.79], 0.85);
                }
            }
        }
        let rust = smooth(0.60, 0.80, grain * 0.62 + streak * 0.30 + (1.0 - smooth(0.0, 0.35, edge)) * 0.16);
        let faded = mix3(color, [0.42, 0.40, 0.38], 0.10 + 0.14 * grain);
        let c = mix3(mul3(faded, shade * (0.84 + 0.22 * speck)), mul3([0.23, 0.085, 0.030], 0.7 + 0.6 * speck), rust * 0.85);
        Texel { color: c, rough: 0.52 + 0.36 * rust + 0.08 * speck, ao: 0.6 + 0.4 * smooth(0.0, 0.20, edge), height: high - 0.002 * rust * speck, ..default() }
    }

    /// Smooth render in light grey; vertex colours set the hue.
    /// Paint on metal, wood and render, years old: chalky where the sun has been, runs of
    /// dirt, chips down to the primer.
    fn paint(&self, u: f32, v: f32) -> Texel {
        let g = self.noise.fbm(u, v, 7.0);
        let s = self.fine.fbm(u, v, 160.0);
        let runs = self.noise.tile(u * 38.0, v * 3.0, 38, 3) * self.noise.tile(u * 11.0 + 4.0, v * 2.0, 11, 2);
        let dirt = smooth(0.30, 0.62, runs) * 0.16 + smooth(0.55, 0.78, self.noise.fbm(u + 0.3, v + 0.6, 5.0)) * 0.10;
        let (d, id) = self.stones(u + 0.2, v + 0.5, 190.0);
        let chip = smooth(0.42 + 0.25 * s, 0.20, d) * (id > 0.975) as u8 as f32;
        let k = (0.84 + 0.13 * g + 0.04 * s) * (1.0 - dirt);
        Texel { color: mix3([k, k, k * 0.992], [0.42, 0.40, 0.38], chip * 0.8), rough: 0.60 + 0.14 * s + 0.10 * g + 0.1 * chip, height: 0.0007 * s + 0.0010 * g - 0.0009 * chip, ..default() }
    }

    /// Runner paint: satin, scuffed at random, with anti-slip dots.
    fn cue(&self, u: f32, v: f32) -> Texel {
        let g = self.noise.fbm(u, v, 9.0);
        let s = self.fine.fbm(u, v, 110.0);
        let scuff = smooth(0.62, 0.80, self.noise.fbm(u + 0.37, v, 24.0) * 0.6 + s * 0.4);
        let (x, y) = (u * 2.0, v * 2.0);
        let row = (y / 0.0625).floor();
        let dx = grid(x + if row as i32 % 2 == 0 { 0.03125 } else { 0.0 }, 0.0625);
        let dot = 1.0 - smooth(0.010, 0.016, Vec2::new(dx, grid(y + 0.03125, 0.0625)).length());
        let k = 0.90 + 0.12 * g - 0.22 * scuff;
        Texel { color: [k; 3], rough: 0.36 + 0.30 * scuff + 0.10 * s, height: 0.0016 * dot - 0.0004 * scuff, ..default() }
    }

    fn steel(&self, u: f32, v: f32) -> Texel {
        // Brushed along v.
        let brushed = self.fine.tile(u * 256.0, v * 6.0, 256, 6) * 0.6 + self.fine.tile(u * 128.0, v * 4.0 + 9.0, 128, 4) * 0.4;
        let g = self.noise.fbm(u, v, 8.0);
        let k = 0.84 + 0.07 * brushed + 0.12 * g;
        Texel { color: [k; 3], rough: 0.32 + 0.14 * brushed + 0.16 * g, metal: 0.90, height: 0.00035 * brushed, ..default() }
    }

    /// Galvanised duct: spangle, standing seams, a flange every metre.
    fn duct(&self, u: f32, v: f32) -> Texel {
        let (x, y) = (u * 2.0, v * 2.0);
        // Crystalline spangle: nearest of a few jittered points.
        let (gx, gy) = ((u * 32.0).floor(), (v * 32.0).floor());
        let mut best = (9.0f32, 0.0);
        for (dx, dy) in [(-1.0, -1.0), (0.0, -1.0), (1.0, -1.0), (-1.0, 0.0), (0.0, 0.0), (1.0, 0.0), (-1.0, 1.0), (0.0, 1.0), (1.0, 1.0)] {
            let (i, j) = (((gx + dx) as i32).rem_euclid(32), ((gy + dy) as i32).rem_euclid(32));
            let p = Vec2::new(gx + dx + self.noise.cell(i, j), gy + dy + self.noise.cell(i + 31, j + 17));
            let d = p.distance(Vec2::new(u, v) * 32.0);
            if d < best.0 {
                best = (d, self.noise.cell(i + 5, j + 40));
            }
        }
        let flange = 1.0 - smooth(0.018, 0.030, grid(y, 1.0));
        let rib = (1.0 - smooth(0.0, 0.016, grid(x, 0.25))) * 0.6;
        let k = 0.70 + 0.20 * best.1 + 0.10 * flange;
        Texel { color: [k, k * 1.01, k * 1.03], rough: 0.30 + 0.22 * best.1, metal: 0.88, ao: 1.0 - 0.25 * rib, height: 0.016 * flange + 0.006 * rib, ..default() }
    }

    /// Concrete as it was poured and floated: sand and pebbles just under the skin, pits
    /// where air came out, sweeps of the trowel, and a net of hairlines.
    fn poured(&self, u: f32, v: f32) -> Texel {
        let sand = self.fine.fbm(u, v, 256.0);
        let g = self.noise.fbm(u, v, 5.0);
        let blot = self.noise.fbm(u + 0.41, v + 0.13, 11.0);
        // Pebbles show where the skin has worn off.
        let bare = smooth(0.50, 0.66, self.noise.fbm(u + 0.7, v + 0.2, 6.0));
        let (d, id) = self.stones(u, v, 170.0);
        let pebble = smooth(0.42, 0.20, d) * bare * (id > 0.45) as u8 as f32;
        let (p, pid) = self.stones(u + 0.3, v + 0.6, 230.0);
        let pit = smooth(0.26, 0.12, p) * (pid > 0.90) as u8 as f32;
        // Sweeps: arcs of a blade as wide as an arm.
        let sweep = self.noise.tile(u * 6.0 + 1.5 * self.noise.tile(u * 3.0, v * 3.0, 3, 3), v * 42.0, 6, 42);
        // Hairlines that wander, and are gone again.
        let bend = self.noise.fbm(u, v, 9.0) * 0.045;
        let c = (self.noise.fbm(u + bend, v + 0.31, 4.0) - self.noise.fbm(u + 0.63, v + bend, 4.0)).abs();
        let hair = (1.0 - smooth(0.0006, 0.0030, c)) * smooth(0.46, 0.66, self.noise.fbm(u + 0.2, v + 0.9, 3.0));
        let k = (0.80 + 0.16 * g + 0.10 * blot + 0.10 * sand + 0.05 * sweep) * (1.0 - 0.26 * pit) * (1.0 - 0.34 * hair);
        let stone = mix3([0.44, 0.43, 0.41], mix3([0.30, 0.29, 0.28], [0.56, 0.52, 0.46], id), pebble * 0.75);
        Texel {
            color: mul3(stone, k),
            rough: 0.84 + 0.10 * sand - 0.10 * sweep * (1.0 - bare) - 0.06 * pebble,
            ao: (1.0 - 0.45 * pit) * (1.0 - 0.30 * hair),
            height: 0.0010 * sand + 0.0007 * sweep - 0.0016 * pit - 0.0012 * hair + 0.0010 * pebble + 0.0022 * g,
            ..default()
        }
    }

    /// Pebbles rolled into tar: each with a colour and a height of its own, and black
    /// between them.
    fn gravel(&self, u: f32, v: f32) -> Texel {
        let sand = self.fine.fbm(u, v, 256.0);
        let g = self.noise.fbm(u, v, 4.0);
        let (a, ia) = self.stones(u, v, 210.0);
        let (b, ib) = self.stones(u + 0.37, v + 0.71, 330.0);
        let (top, small) = (smooth(0.60, 0.16, a) * (ia > 0.16) as u8 as f32, smooth(0.62, 0.20, b));
        let tone = |i: f32| mix3(mix3([0.20, 0.19, 0.18], [0.46, 0.43, 0.38], (i * 7.3).fract()), [0.36, 0.27, 0.20], ((i * 3.7).fract() > 0.84) as u8 as f32 * 0.7);
        let low = mix3([0.030, 0.029, 0.030], mul3(tone(ib), 0.72), small);
        let c = mix3(low, tone(ia), smooth(0.10, 0.45, top));
        let cover = top.max(small * 0.7);
        Texel {
            color: mul3(c, (0.76 + 0.24 * g + 0.12 * sand) * (0.55 + 0.45 * cover)),
            rough: 0.62 + 0.30 * cover,
            ao: 0.45 + 0.55 * cover,
            height: 0.0085 * top + 0.0038 * small + 0.0008 * sand,
            ..default()
        }
    }

    /// Distance to the nearest of `n` by `n` scattered points, in cells, and that point's
    /// number, 0 to 1.
    fn stones(&self, u: f32, v: f32, n: f32) -> (f32, f32) {
        let (x, y) = (u.rem_euclid(1.0) * n, v.rem_euclid(1.0) * n);
        let (i, j) = (x.floor() as i32, y.floor() as i32);
        let wrap = |v: i32| v.rem_euclid(n as i32);
        let (mut best, mut id) = (9.0f32, 0.0);
        for a in -1..=1 {
            for b in -1..=1 {
                let (c, d) = (wrap(i + a), wrap(j + b));
                let at = (self.fine.cell(c * 3 + 1, d * 7 + 5), self.fine.cell(c * 5 + 90, d * 3 + 41));
                let (dx, dy) = ((i + a) as f32 + 0.15 + 0.7 * at.0 - x, (j + b) as f32 + 0.15 + 0.7 * at.1 - y);
                let q = dx * dx + dy * dy;
                if q < best {
                    (best, id) = (q, self.fine.cell(c * 11 + 7, d * 13 + 3));
                }
            }
        }
        (best.sqrt(), id)
    }

    fn asphalt(&self, u: f32, v: f32) -> Texel {
        let stone = self.fine.fbm(u, v, 256.0);
        let g = self.noise.fbm(u, v, 6.0);
        // Thin wandering cracks where two noise fields cross.
        let c = (self.noise.fbm(u, v, 9.0) - self.noise.fbm(u + 0.31, v + 0.77, 9.0)).abs();
        let crack = (1.0 - smooth(0.0008, 0.0040, c)) * smooth(0.50, 0.64, self.noise.fbm(u + 0.5, v + 0.2, 4.0));
        // Stones of the mix, a few of them pale where tyres have polished them.
        let (d, id) = self.stones(u, v, 300.0);
        let grit = smooth(0.55, 0.20, d) * (id > 0.35) as u8 as f32;
        let k = (0.060 + 0.040 * stone + 0.038 * g + grit * (0.030 + 0.050 * (id > 0.88) as u8 as f32)) * (1.0 - 0.45 * crack);
        Texel { color: [k, k * 1.01, k * 1.05], rough: 0.90 - 0.14 * g - 0.08 * grit, height: 0.0011 * stone + 0.0015 * grit - 0.003 * crack, ..default() }
    }

    fn sidewalk(&self, u: f32, v: f32) -> Texel {
        let (x, y) = (u * 5.4, v * 5.4);
        let face = smooth(0.005, 0.014, grid(x, 0.9).min(grid(y, 0.9)));
        let one = self.fine.cell((x / 0.9) as i32 * 3, (y / 0.9) as i32 * 7);
        let (g, s) = (self.noise.fbm(u, v, 9.0), self.fine.fbm(u, v, 200.0));
        let k = (0.33 + 0.05 * one + 0.09 * g + 0.05 * s) * (0.5 + 0.5 * face);
        Texel { color: [k, k * 0.995, k * 0.97], rough: 0.86, ao: 0.6 + 0.4 * face, height: 0.008 * face + 0.001 * s, ..default() }
    }

    fn grass(&self, u: f32, v: f32) -> Texel {
        let blade = self.fine.tile(u * 256.0, v * 64.0, 256, 64) * 0.6 + self.fine.tile(u * 128.0 + 40.0, v * 32.0, 128, 32) * 0.4;
        let g = self.noise.fbm(u, v, 6.0);
        let k = 0.55 + 0.6 * blade + 0.25 * g;
        Texel { color: [k * (0.9 + 0.25 * g), k, k * 0.8], rough: 0.92, ao: 0.6 + 0.4 * blade, height: 0.02 * blade, ..default() }
    }

    /// Crash mat: stitched cushions in tough vinyl.
    fn mat(&self, u: f32, v: f32) -> Texel {
        let (x, y) = (u * 2.0, v * 2.0);
        let (dx, dy) = (grid(x, 0.5), grid(y, 0.5));
        let puff = (smooth(0.0, 0.16, dx) * smooth(0.0, 0.16, dy)).sqrt();
        let d = dx.min(dy);
        let stitch = if (0.012..0.020).contains(&d) && ((x + y) * 40.0).fract() < 0.55 { 1.0 } else { 0.0 };
        let s = self.fine.fbm(u, v, 180.0);
        let k = 0.72 + 0.26 * puff + 0.06 * s;
        let color = if stitch > 0.0 { [2.6, 2.2, 1.6] } else { [k; 3] };
        Texel { color, rough: 0.48 + 0.12 * s, ao: 0.55 + 0.45 * puff, height: 0.045 * puff + 0.0005 * s, ..default() }
    }

    /// Dark blue cells with cut corners, silver threads between and across them.
    fn solar(&self, u: f32, v: f32) -> Texel {
        let (x, y) = (u * 6.0, v * 6.0);
        let (dx, dy) = (grid(x, 1.0), grid(y, 1.0));
        let gap = dx.min(dy) < 0.022 || dx + dy < 0.14;
        let wire = grid(x + 0.5, 0.333) < 0.012;
        let one = self.fine.cell(x as i32 * 5, y as i32 * 3);
        let dust = self.noise.fbm(u, v, 8.0);
        let color = if gap { [0.30, 0.31, 0.33] } else if wire { [0.16, 0.18, 0.22] } else { [0.010 + 0.006 * one, 0.017 + 0.010 * one, 0.050 + 0.030 * one] };
        Texel { color, rough: 0.10 + 0.14 * dust, height: if gap { 0.0008 } else { 0.0 }, ..default() }
    }

    /// Eight meshes across, thread over and under thread.
    fn net(&self, u: f32, v: f32) -> Texel {
        let (x, y) = ((u + v) * 8.0, (u - v) * 8.0);
        let (dx, dy) = (grid(x, 1.0), grid(y, 1.0));
        let d = dx.min(dy);
        let round = (1.0 - (d / 0.13).min(1.0).powi(2)).max(0.0).sqrt();
        let g = self.noise.fbm(u, v, 8.0);
        let k = 0.55 + 0.40 * round + 0.12 * g;
        Texel { color: [k; 3], rough: 0.62, height: 0.004 * round, window: (d < 0.13) as u8 as f32, ..default() }
    }

    fn skylight(&self, u: f32, v: f32) -> Texel {
        let (x, y) = (u * 2.4, v * 2.4);
        let d = grid(x, 0.8).min(grid(y, 1.2));
        if d < 0.030 {
            return Texel { color: [0.62, 0.63, 0.64], rough: 0.40, metal: 0.6, height: 0.020, ..default() };
        }
        let one = self.fine.cell((x / 0.8) as i32 * 5, (y / 1.2) as i32 * 3);
        let dust = self.noise.fbm(u, v, 10.0);
        Texel {
            color: [0.050 + 0.02 * one, 0.085 + 0.02 * one, 0.105 + 0.02 * one],
            rough: 0.06 + 0.20 * smooth(0.55, 0.8, dust),
            ao: 0.6 + 0.4 * smooth(0.03, 0.12, d),
            glow: mul3([1.0, 0.78, 0.50], 0.42 + 0.2 * one),
            ..default()
        }
    }
}

// --- indoors ------------------------------------------------------------------------------

impl Painter {
    /// Paint put on with a roller: a fine orange peel, passes that lap a little, and the
    /// marks of years at about the height of hands.
    fn plaster(&self, u: f32, v: f32) -> Texel {
        let peel = self.fine.fbm(u, v, 256.0);
        let broad = self.noise.fbm(u, v, 4.0);
        let pass = self.noise.tile(u * 13.0, v * 2.0, 13, 2);
        let scuff = smooth(0.70, 0.86, self.noise.fbm(u + 0.31, v + 0.17, 9.0));
        Texel { color: mul3([0.86, 0.86, 0.855], 0.93 + 0.08 * broad + 0.03 * pass - 0.05 * scuff), rough: 0.72 + 0.10 * peel - 0.10 * scuff, height: 0.0011 * peel, ..default() }
    }

    /// Slabs ninety centimetres square with a hair between them. Each is cut from another
    /// part of the block: its own veins, its own turn, a shade of its own.
    fn marble(&self, u: f32, v: f32) -> Texel {
        const N: f32 = 4.0;
        let (sx, sy) = ((u * N).floor(), (v * N).floor());
        let (fx, fy) = (u * N - sx, v * N - sy);
        let own = self.fine.cell(sx as i32 * 7 + 5, sy as i32 * 11 + 3);
        let (a, b) = if own > 0.5 { (fx, fy) } else { (fy, 1.0 - fx) };
        let (x, y) = (a + own * 37.0, b + self.fine.cell(sx as i32 + 40, sy as i32 + 9) * 53.0);
        // Veins run one way through the block and only waver; they come and go.
        let bend = (self.noise.at(x * 1.6, y * 1.6) - 0.5) * 0.34 + (self.noise.at(x * 5.3 + 9.0, y * 5.3) - 0.5) * 0.11 + (self.noise.at(x * 17.0, y * 17.0 + 4.0) - 0.5) * 0.035;
        let way = x * 0.52 + y * 0.85 + bend;
        let vein = |f: f32, thin: f32, salt: f32| {
            let v = way * f + salt;
            let one = self.fine.cell(v.floor() as i32 + 60, (salt * 10.0) as i32);
            let d = (v - v.floor() - 0.25 - 0.5 * one).abs() / f;
            1.0 - smooth(thin * 0.25, thin, d)
        };
        let some = |f: f32, o: f32| smooth(0.42, 0.72, self.noise.at(x * f + o, y * f));
        let strong = vein(1.5, 0.010, 0.3) * some(1.9, 7.0);
        let faint = vein(4.3, 0.013, 0.7) * some(3.1, 21.0) * 0.55 + vein(0.8, 0.09, 0.1) * 0.22;
        let cloud = self.noise.at(x * 2.0 + 3.0, y * 2.0) * 0.6 + self.noise.at(x * 6.0, y * 6.0 + 5.0) * 0.4;
        let speck = self.fine.fbm(u, v, 128.0);
        let edge = fx.min(1.0 - fx).min(fy).min(1.0 - fy) * 0.9;
        let joint = 1.0 - smooth(0.0012, 0.0030, edge);
        // Feet dull the middle of the way, never the edges.
        let worn = smooth(0.45, 0.75, self.noise.fbm(u, v, 3.0));
        let k = (0.80 + 0.10 * own + 0.12 * cloud + 0.04 * speck) * (1.0 - 0.36 * strong) * (1.0 - 0.26 * faint) * (1.0 - 0.62 * joint);
        Texel { color: mix3(mul3([0.90, 0.89, 0.875], k), mul3([0.62, 0.52, 0.40], k), strong * 0.35), rough: 0.38 + 0.14 * worn + 0.04 * speck + 0.36 * joint, ao: 1.0 - 0.4 * joint, height: -0.0016 * joint + 0.0004 * own, ..default() }
    }

    /// Boards eighteen centimetres wide, laid end to end and never in step.
    fn wood(&self, u: f32, v: f32) -> Texel {
        const ROWS: f32 = 16.0;
        let row = (v * ROWS).floor();
        let across = v * ROWS - row;
        let start = self.fine.cell(row as i32 * 13, 5);
        let run = (u + start).rem_euclid(1.0) * 2.0;
        let board = run.floor();
        let along = run - board;
        let own = self.fine.cell(row as i32 * 3 + 1, board as i32 * 17 + 2);
        let other = self.fine.cell(row as i32 * 5 + 77, board as i32 * 23 + 8);
        // Rings cut at a slant: long lines that swell round a knot here and there.
        let (x, y) = (along * 1.44 + own * 31.0, across * 0.18 + other * 19.0);
        let knot = Vec2::new(along - 0.2 - 0.6 * other, (across - 0.5) * 0.14);
        let swirl = if own > 0.86 { (-knot.length_squared() * 900.0).exp() } else { 0.0 };
        let ring = (y * 95.0 + self.noise.at(x * 1.7, y * 14.0) * 3.4 + swirl * 5.0).rem_euclid(1.0);
        let late = smooth(0.35, 0.95, ring) * (1.0 - smooth(0.95, 1.0, ring));
        let pore = self.fine.at(x * 14.0, y * 900.0);
        let gap = ((across.min(1.0 - across) * 0.18) / 0.0016).min(along.min(1.0 - along) * 1.44 / 0.0016).min(1.0);
        let k = (0.62 + 0.26 * own) * (1.0 - 0.26 * late) * (0.94 + 0.10 * pore) * (1.0 - 0.22 * swirl) * (0.25 + 0.75 * gap);
        Texel { color: mix3(mul3([1.0, 0.98, 0.95], k), mul3([1.0, 0.86, 0.70], k), 0.4 * other), rough: 0.34 + 0.12 * late + 0.14 * pore + 0.3 * (1.0 - gap), ao: 0.6 + 0.4 * gap, height: -0.0009 * (1.0 - gap) - 0.00012 * pore, ..default() }
    }

    /// Tiles half a metre square, every other one turned: loops in rows, with a thread of
    /// another shade running through.
    fn carpet(&self, u: f32, v: f32) -> Texel {
        let (sx, sy) = ((u * 4.0).floor(), (v * 4.0).floor());
        let turned = (sx + sy) as i32 % 2 == 0;
        let (x, y) = if turned { (u, v) } else { (v, u) };
        let own = self.fine.cell(sx as i32 + 3, sy as i32 * 9 + 1);
        let (rx, ry) = ((x * 384.0).fract(), (y * 512.0).fract());
        let loop_ = (rx * std::f32::consts::PI).sin() * (0.6 + 0.4 * (ry * std::f32::consts::PI).sin());
        let thread = self.fine.cell((x * 384.0) as i32, 7 + own as i32);
        let fleck = self.fine.cell((x * 384.0) as i32, (y * 512.0) as i32);
        let band = smooth(0.52, 0.68, self.noise.tile(x * 32.0, y * 4.0, 32, 4));
        let seam = (u * 4.0 - sx).min(1.0 - (u * 4.0 - sx)).min(v * 4.0 - sy).min(1.0 - (v * 4.0 - sy)) * 0.5;
        let trod = self.noise.fbm(u, v, 3.0);
        let k = (0.62 + 0.30 * loop_) * (0.86 + 0.16 * own) * (0.90 + 0.22 * thread * band + 0.10 * fleck) * (0.90 + 0.16 * trod) * (0.70 + 0.30 * smooth(0.0, 0.004, seam));
        Texel { color: mul3([0.96, 0.96, 0.97], k), rough: 0.96, ao: 0.75 + 0.25 * loop_, height: 0.0014 * loop_, ..default() }
    }
}

// --- billboards ---------------------------------------------------------------------------

/// Rows of a 5x7 letter, most significant of five bits on the left.
fn glyph(c: char) -> [u8; 7] {
    match c {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1E],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x02, 0x12, 0x0C],
        ',' => [0x00, 0x00, 0x00, 0x00, 0x04, 0x04, 0x08],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        _ => [0; 7],
    }
}

/// Coverage of a line of text whose letters are `h` tall, starting at `(x0, y0)`.
fn lettering(text: &str, x: f32, y: f32, x0: f32, y0: f32, h: f32) -> bool {
    let p = h / 7.0;
    let (gx, gy) = ((x - x0) / p, (y - y0) / p);
    if gx < 0.0 || !(0.0..7.0).contains(&gy) {
        return false;
    }
    let (i, col) = ((gx / 6.0) as usize, (gx % 6.0) as usize);
    col < 5 && text.chars().nth(i).is_some_and(|c| glyph(c)[gy as usize] >> (4 - col) & 1 == 1)
}

fn text_width(text: &str, h: f32) -> f32 {
    (text.len() as f32 * 6.0 - 1.0) * h / 7.0
}

/// All brands are made up for this city.
const BRANDS: [(&str, &str, [f32; 3], [f32; 3], [f32; 3]); SIGNS] = [
    ("HALCYA", "SLEEP ABOVE THE NOISE", [0.02, 0.07, 0.20], [0.10, 0.45, 0.80], [0.85, 0.95, 1.0]),
    ("NOODLE ARC", "OPEN UNTIL THE LAST RUNNER", [0.42, 0.03, 0.02], [0.95, 0.30, 0.04], [1.0, 0.92, 0.55]),
    ("TIDEWELL", "WATER FROM THIN AIR", [0.01, 0.22, 0.24], [0.05, 0.62, 0.60], [0.92, 1.0, 0.98]),
    ("MOONMILK", "SOFT SERVE AT ALTITUDE", [0.20, 0.06, 0.30], [0.80, 0.28, 0.62], [1.0, 0.90, 0.96]),
    ("GLIDEWAY", "SKIP THE STREET", [0.55, 0.55, 0.52], [0.92, 0.90, 0.84], [0.85, 0.05, 0.03]),
    ("SOLVARI", "ROOFS THAT PAY RENT", [0.60, 0.26, 0.01], [1.0, 0.62, 0.08], [0.06, 0.05, 0.05]),
    ("PIXA TEA", "SMALL CUP BIG VIEW", [0.02, 0.16, 0.07], [0.20, 0.62, 0.24], [0.98, 0.98, 0.80]),
    ("RUN FREE", "THE CITY IS YOURS", [0.015, 0.015, 0.02], [0.10, 0.10, 0.13], [1.0, 0.16, 0.05]),
    // City of Vera clean-room original brands (indices 8..16).
    ("PRK TECH", "VERTIGO ENGINEERED", [0.02, 0.14, 0.42], [0.10, 0.62, 1.0], [0.96, 0.99, 1.0]),
    ("SKYARC", "ELEVATE EVERY STEP", [0.46, 0.03, 0.08], [0.96, 0.16, 0.22], [1.0, 0.96, 0.92]),
    ("REFLEX", "PURE FLOW VELOCITY", [0.02, 0.28, 0.36], [0.08, 0.86, 0.94], [0.03, 0.06, 0.10]),
    ("VERA TRANSIT", "EXPRESS SKYLINE RAIL", [0.04, 0.08, 0.24], [0.18, 0.42, 0.92], [0.94, 0.98, 1.0]),
    ("HELIOS", "SOLAR SPIRE NETWORK", [0.52, 0.18, 0.01], [1.0, 0.56, 0.08], [0.08, 0.04, 0.02]),
    ("POLARIS", "HIGH ALTITUDE LIVING", [0.03, 0.06, 0.26], [0.12, 0.34, 0.86], [0.55, 0.96, 1.0]),
    ("AEROFLOW", "ZERO DRAG KINETICS", [0.04, 0.22, 0.18], [0.12, 0.78, 0.56], [0.95, 1.0, 0.96]),
    ("FOUNDRY", "CORE REACTOR SECTOR", [0.36, 0.09, 0.01], [0.95, 0.38, 0.04], [1.0, 0.90, 0.62]),
];

fn sign(u: f32, v: f32) -> Texel {
    let (i, j) = (((u * 4.0) as usize).min(3), ((v * 4.0) as usize).min(3));
    let k = j * 4 + i;
    let (name, line, low, high, ink) = BRANDS[k];
    // Two units wide, one tall.
    let (x, y) = ((u * 4.0 - i as f32) * 2.0, v * 4.0 - j as f32);
    let border = x.min(2.0 - x).min(y).min(1.0 - y);
    if border < 0.022 {
        return Texel { color: [0.05, 0.05, 0.055], rough: 0.4, metal: 0.5, height: 0.03, ..default() };
    }
    let mut c = mix3(high, low, (y * 0.8 + x * 0.15).min(1.0));
    // One bold emblem per brand, built from circles, stripes and wedges.
    let p = Vec2::new(x - 1.62, y - 0.36);
    let r = p.length();
    let emblem = match k % 8 {
        0 => r < 0.22 && (p - Vec2::new(0.10, -0.06)).length() > 0.19,
        1 => (0.10..0.26).contains(&r) && p.y > -0.02 && (r * 25.0).fract() < 0.62 || p.y.abs() < 0.02 && p.x.abs() < 0.28,
        2 => (p.y - 0.06 * (p.x * 16.0).sin()).abs() < 0.025 || (p.y - 0.12 - 0.06 * (p.x * 16.0).sin()).abs() < 0.025 && r < 0.4,
        3 => r < 0.14 || p.y > 0.0 && p.y < 0.30 && p.x.abs() < 0.15 * (1.0 - p.y / 0.30),
        4 => (p.x + p.y * 0.8).rem_euclid(0.14) < 0.07 && r < 0.26,
        5 => r < 0.12 || (0.16..0.25).contains(&r) && (p.y.atan2(p.x) * 6.0 / std::f32::consts::PI).rem_euclid(1.0) < 0.5,
        6 => p.x.abs() < 0.16 && p.y.abs() < 0.13 || (0.09..0.125).contains(&(p - Vec2::new(0.18, 0.0)).length()),
        _ => (p.x - p.y * 0.5).abs() < 0.05 && p.y.abs() < 0.24 || (p.x + 0.12 - p.y * 0.5).abs() < 0.03 && p.y.abs() < 0.17,
    };
    let h = (1.22 / text_width(name, 1.0)).min(0.34);
    let title = lettering(name, x, y, 0.10, 0.36, h);
    let small = lettering(line, x, y, 0.10, 0.80, (1.75 / text_width(line, 1.0)).min(0.085));
    let on = emblem || title || small;
    if on {
        c = ink;
    }
    let glow = if on { mul3(ink, 1.0) } else { mul3(c, 0.34) };
    Texel { color: c, rough: 0.35, height: if on { 0.006 } else { 0.0 }, glow, ..default() }
}

/// What the signs of the districts say, in the order they are numbered, and their colour.
const PLATES: [(&str, &str, [f32; 3]); 8] = [
    ("STARTER PLAZA", "FIRST STEPS, LOW ROOFS", [1.0, 0.34, 0.05]),
    ("DOWNTOWN", "GLASS, WIND AND WALLRUNS", [0.95, 0.08, 0.05]),
    ("WATERFRONT", "CRANES, CONTAINERS, SHIPS", [1.0, 0.62, 0.05]),
    ("THE SPIRE", "ONLY WAY IS UP", [0.10, 0.75, 0.95]),
    ("NEON MIDTOWN", "OPEN ALL NIGHT", [1.0, 0.16, 0.52]),
    ("MEGATOWER SITE", "HELMETS ARE A GOOD IDEA", [1.0, 0.45, 0.04]),
    ("ROOFTOP SCHOOL", "LEARN IT ALL", [0.20, 0.85, 0.45]),
    ("SKYLINE", "MIND THE GAP", [0.80, 0.84, 0.90]),
];

/// Four times as wide as high.
fn plate(u: f32, v: f32) -> Texel {
    let (i, j) = (((u * 2.0) as usize).min(1), ((v * 4.0) as usize).min(3));
    let (name, line, ink) = PLATES[j * 2 + i];
    let (x, y) = ((u * 2.0 - i as f32) * 4.0, v * 4.0 - j as f32);
    let border = x.min(4.0 - x).min(y).min(1.0 - y);
    let white = [0.92, 0.94, 0.96];
    if border < 0.035 {
        return Texel { color: if border < 0.014 { [0.05, 0.05, 0.055] } else { white }, rough: 0.4, metal: 0.2, height: 0.01, glow: if border < 0.014 { [0.0; 3] } else { mul3(white, 0.30) }, ..default() };
    }
    // An arrow in the colour of the place, its name, and a word about it.
    let a = Vec2::new(x - 0.46, y - 0.50);
    let shaft = a.x.abs() < 0.055 && (-0.06..0.27).contains(&a.y);
    let head = a.y > -0.29 && a.y < -0.02 && a.x.abs() < (a.y + 0.29) * 0.82;
    let h = (2.95 / text_width(name, 1.0)).min(0.40);
    let title = lettering(name, x, y, 0.86, 0.20, h);
    let small = lettering(line, x, y, 0.87, 0.70, (2.7 / text_width(line, 1.0)).min(0.125));
    let stripe = (0.055..0.085).contains(&(1.0 - y)) || (0.055..0.085).contains(&y);
    let (c, g) = if shaft || head || stripe { (ink, 1.0) } else if title { (white, 0.95) } else if small { (mul3(white, 0.75), 0.55) } else { ([0.012, 0.020, 0.032], 0.0) };
    Texel { color: c, rough: 0.42, height: if g > 0.0 { 0.004 } else { 0.0 }, glow: mul3(c, g), ..default() }
}

// --- building the maps --------------------------------------------------------------------

/// Level-0 pixels of all maps, before mips.
struct Raw {
    n: usize,
    color: Vec<u8>,
    normal: Vec<u8>,
    orm: Vec<u8>,
    glow: Vec<u8>,
}

fn srgb(v: f32) -> u8 {
    let v = v.clamp(0.0, 1.0);
    let s = if v < 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
    (s * 255.0 + 0.5) as u8
}

fn byte(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// Split work over rows; `f` fills one row of `width` items.
fn rows<T: Send>(out: &mut [T], width: usize, threads: usize, f: impl Fn(usize, &mut [T]) + Sync) {
    let per = out.len().div_ceil(width).div_ceil(threads).max(1);
    std::thread::scope(|s| {
        for (k, part) in out.chunks_mut(per * width).enumerate() {
            let f = &f;
            s.spawn(move || {
                for (i, row) in part.chunks_mut(width).enumerate() {
                    f(k * per + i, row);
                }
            });
        }
    });
}

fn paint(kind: Kind, n: usize, threads: usize) -> Raw {
    let p = Painter::new(kind);
    let mut px = vec![Texel::default(); n * n];
    rows(&mut px, n, threads, |y, row| {
        for (x, t) in row.iter_mut().enumerate() {
            *t = p.at((x as f32 + 0.5) / n as f32, (y as f32 + 0.5) / n as f32);
        }
    });
    let step = kind.tile() / n as f32;
    let mut normal = vec![0u8; n * n * 4];
    rows(&mut normal, n * 4, threads, |y, row| {
        let h = |x: usize, y: usize| px[(y % n) * n + x % n].height;
        for x in 0..n {
            let dx = (h(x + 1, y) - h(x + n - 1, y)) / (2.0 * step.x);
            let dy = (h(x, y + 1) - h(x, y + n - 1)) / (2.0 * step.y);
            // Steep steps between textures of depth would alias; soften them.
            let v = Vec3::new((-dx).clamp(-1.6, 1.6), (-dy).clamp(-1.6, 1.6), 1.0).normalize();
            row[x * 4..x * 4 + 4].copy_from_slice(&[byte(v.x * 0.5 + 0.5), byte(v.y * 0.5 + 0.5), byte(v.z * 0.5 + 0.5), 255]);
        }
    });
    let pack = |f: &(dyn Fn(&Texel) -> [u8; 4] + Sync)| {
        let mut out = vec![0u8; n * n * 4];
        rows(&mut out, n * 4, threads, |y, row| {
            for x in 0..n {
                row[x * 4..x * 4 + 4].copy_from_slice(&f(&px[y * n + x]));
            }
        });
        out
    };
    Raw {
        n,
        // Holes are where there is no thread.
        color: pack(&|t| [srgb(t.color[0]), srgb(t.color[1]), srgb(t.color[2]), if kind == Kind::Net { byte(t.window) } else { 255 }]),
        normal,
        orm: pack(&|t| [byte(t.ao), byte(t.rough), byte(t.metal), byte(t.window)]),
        glow: if kind.glows() { pack(&|t| [srgb(t.glow[0]), srgb(t.glow[1]), srgb(t.glow[2]), 255]) } else { Vec::new() },
    }
}

/// Upload with a full mip chain, so distant surfaces do not shimmer.
fn image(level0: &[u8], n: usize, is_color: bool, clamp: bool) -> Image {
    let mut data = level0.to_vec();
    let (mut from, mut size, mut mips) = (level0.to_vec(), n, 1);
    while size > 1 {
        let h = size / 2;
        let mut to = vec![0u8; h * h * 4];
        for y in 0..h {
            for x in 0..h {
                for c in 0..4 {
                    let at = |dx: usize, dy: usize| from[((y * 2 + dy) * size + x * 2 + dx) * 4 + c] as f32;
                    let v = [at(0, 0), at(1, 0), at(0, 1), at(1, 1)];
                    // Average light, not code values: squaring is close to sRGB.
                    to[(y * h + x) * 4 + c] = if is_color && c < 3 {
                        (v.iter().map(|v| v * v).sum::<f32>() * 0.25).sqrt() as u8
                    } else {
                        (v.iter().sum::<f32>() * 0.25 + 0.5) as u8
                    };
                }
            }
        }
        data.extend_from_slice(&to);
        from = to;
        size = h;
        mips += 1;
    }
    let format = if is_color { TextureFormat::Rgba8UnormSrgb } else { TextureFormat::Rgba8Unorm };
    let extent = Extent3d { width: n as u32, height: n as u32, depth_or_array_layers: 1 };
    let mut img = Image::new_uninit(extent, TextureDimension::D2, format, RenderAssetUsages::RENDER_WORLD);
    img.data = Some(data);
    img.texture_descriptor.mip_level_count = mips;
    let wrap = if clamp { ImageAddressMode::ClampToEdge } else { ImageAddressMode::Repeat };
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: wrap,
        address_mode_v: wrap,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 16,
        ..default()
    });
    img
}

/// Surfaces of clothes and gear, small and tiling.
pub struct Cloths {
    /// Threads, the stronger ones of ripstop among them, and the creases of something that
    /// has been worn for a year.
    pub weave: Image,
    /// Where it has been worn smooth, scuffed or rubbed bare, in the channel for roughness.
    pub wear: Image,
    /// Its dye: pale along the creases, uneven, spotted here and there.
    pub dye: Image,
    /// Diagonal carbon fibre: shade and bumps.
    pub carbon: Image,
    pub carbon_bumps: Image,
}

/// Size of one tile of cloth and of carbon fibre, metres.
pub const CLOTH_TILE: f32 = crate::flesh::TILE;
pub const FIBRE_TILE: f32 = 0.0085;

/// How high a piece of cloth lies at a place of its tile: creases and slack, in millimetres,
/// and how much of a crease there is, 0 to 1.
fn creased(noise: &Noise, u: f32, v: f32) -> (f32, f32) {
    // Sharp where the cloth was folded, soft between: bent by a slower field so that no two
    // run alike.
    let bend = Vec2::new(noise.fbm(u, v, 3.0), noise.fbm(u + 0.37, v + 0.71, 3.0)) * 0.20;
    let fold = |n: f32, o: f32| {
        let f = noise.fbm(u + bend.x + o, v + bend.y + o * 0.7, n);
        1.0 - ((f - 0.5).abs() * 9.0).min(1.0)
    };
    let (broad, fine) = (fold(3.0, 0.0), fold(7.0, 0.43));
    let some = smooth(0.38, 0.62, noise.fbm(u + 0.2, v + 0.5, 2.0));
    let sharp = broad.powi(3) * 0.75 + fine.powi(3) * 0.40 * some;
    (noise.fbm(u, v, 5.0) * 1.5 + sharp * 0.75, sharp.min(1.0))
}

pub fn cloths() -> Cloths {
    // Bumps from a height in millimetres on a tile of this size.
    let bumps = |h: &(dyn Fn(f32, f32) -> f32 + Sync), n: usize, tile: f32| {
        let mut high = vec![0f32; n * n];
        rows(&mut high, n, 8, |y, row| row.iter_mut().enumerate().for_each(|(x, v)| *v = h(x as f32 / n as f32, y as f32 / n as f32)));
        let at = |x: usize, y: usize| high[(y % n) * n + x % n];
        // Millimetres over two texels.
        let k = 1.0 / (2.0 * tile * 1000.0 / n as f32);
        let mut out = vec![0u8; n * n * 4];
        rows(&mut out, n * 4, 8, |y, row| {
            for x in 0..n {
                let v = Vec3::new(((at(x + n - 1, y) - at(x + 1, y)) * k).clamp(-1.4, 1.4), ((at(x, y + n - 1) - at(x, y + 1)) * k).clamp(-1.4, 1.4), 1.0).normalize();
                row[x * 4..x * 4 + 4].copy_from_slice(&[byte(v.x * 0.5 + 0.5), byte(v.y * 0.5 + 0.5), byte(v.z * 0.5 + 0.5), 255]);
            }
        });
        image(&out, n, false, false)
    };
    let (noise, grain) = (Noise::new(64, 4711), Noise::new(256, 1147));
    const THREADS: f32 = 224.0;
    // A thread is highest where it crosses over another.
    let thread = |a: f32, along: f32| (a.fract() * std::f32::consts::PI).sin().powf(0.7) * (0.55 + 0.45 * (along.fract() * std::f32::consts::PI).sin());
    let weave = |u: f32, v: f32| {
        let (x, y) = (u * THREADS, v * THREADS);
        let plain = if (x as i32 + y as i32) % 2 == 0 { thread(x, y) } else { thread(y, x) };
        let strong = (x as i32 % 8 == 0) as u8 as f32 * (x.fract() * std::f32::consts::PI).sin() + (y as i32 % 8 == 0) as u8 as f32 * (y.fract() * std::f32::consts::PI).sin();
        // Some threads are thicker for a stretch.
        let slub = smooth(0.70, 0.86, grain.tile(x * 0.03125 * 32.0 / 28.0 * 7.0 / 8.0, y * 0.25, 7 * 8, 56));
        plain * 0.16 + strong.min(1.0) * 0.13 + slub * 0.05 + creased(&noise, u, v).0
    };
    let twill = |u: f32, v: f32| {
        let (x, y) = (u * 8.0, v * 8.0);
        if (x as i32 + y as i32).rem_euclid(4) < 2 { (x.fract() * std::f32::consts::PI).sin().sqrt() } else { (y.fract() * std::f32::consts::PI).sin().sqrt() }
    };
    const N: usize = 128;
    let mut shade = Vec::with_capacity(N * N * 4);
    for y in 0..N {
        for x in 0..N {
            let (u, v) = (x as f32 / N as f32, y as f32 / N as f32);
            let across = (((u * 8.0) as i32 + (v * 8.0) as i32).rem_euclid(4) < 2) as u8 as f32;
            let g = byte(0.40 + 0.38 * across + 0.18 * twill(u, v));
            shade.extend([g, g, g, 255]);
        }
    }
    const W: usize = 1024;
    let mut worn = vec![0u8; W * W * 4];
    let mut dyed = vec![0u8; W * W * 4];
    rows(&mut worn, W * 4, 8, |y, row| {
        for x in 0..W {
            let (u, v) = (x as f32 / W as f32, y as f32 / W as f32);
            // Broad patches rubbed smooth, fine scuffs across them, and grime in between.
            let rubbed = smooth(0.52, 0.74, noise.fbm(u, v, 5.0));
            let scuff = smooth(0.60, 0.82, noise.tile(u * 60.0, v * 12.0, 60, 12) * 0.55 + noise.tile(u * 32.0 + 7.0, v * 32.0, 32, 32) * 0.45);
            let rough = 0.90 - 0.24 * rubbed + 0.18 * scuff - 0.10 * creased(&noise, u, v).1;
            row[x * 4..x * 4 + 4].copy_from_slice(&[255, byte(rough), 255, 255]);
        }
    });
    rows(&mut dyed, W * 4, 8, |y, row| {
        for x in 0..W {
            let (u, v) = (x as f32 / W as f32, y as f32 / W as f32);
            let (a, b) = (u * THREADS, v * THREADS);
            // Warp and weft were never dyed quite alike, nor any two threads.
            let over = (a as i32 + b as i32) % 2 == 0;
            let one = if over { grain.cell(a as i32, 3) } else { grain.cell(b as i32, 91) };
            let edge = creased(&noise, u, v).1;
            let cloud = noise.fbm(u + 0.6, v + 0.1, 4.0);
            let spot = smooth(0.70, 0.84, noise.fbm(u + 0.11, v + 0.83, 6.0));
            let k = (0.70 + 0.11 * one + 0.05 * over as u8 as f32 + 0.22 * edge + 0.16 * (cloud - 0.5)) * (1.0 - 0.13 * spot);
            row[x * 4..x * 4 + 4].copy_from_slice(&[srgb(k), srgb(k * (1.0 - 0.02 * spot)), srgb(k * (1.0 - 0.05 * spot)), 255]);
        }
    });
    Cloths { weave: bumps(&weave, 2048, CLOTH_TILE), wear: image(&worn, W, false, false), dye: image(&dyed, W, true, false), carbon: image(&shade, N, true, false), carbon_bumps: bumps(&|u, v| twill(u, v) * 0.11, N, FIBRE_TILE) }
}

fn cache_file(dir: &Path, kind: Kind, n: usize) -> PathBuf {
    dir.join(format!("v{VERSION}-{kind:?}-{n}.lz4").to_lowercase())
}

fn read_cache(file: &Path, kind: Kind, n: usize) -> Option<Raw> {
    let map = n * n * 4;
    let maps = if kind.glows() { 4 } else { 3 };
    let packed = std::fs::read(file).ok()?;
    // A cut-off or foreign file is simply painted again. Check the claimed size
    // before trusting it with memory.
    let (size, _) = lz4_flex::block::uncompressed_size(&packed).ok()?;
    if size != map * maps {
        return None;
    }
    let data = lz4_flex::block::decompress_size_prepended(&packed).ok().filter(|d| d.len() == size)?;
    let part = |i: usize| data[i * map..(i + 1) * map].to_vec();
    Some(Raw { n, color: part(0), normal: part(1), orm: part(2), glow: if maps == 4 { part(3) } else { Vec::new() } })
}

fn write_cache(file: &Path, r: &Raw) {
    let data = [&r.color[..], &r.normal, &r.orm, &r.glow].concat();
    let part = file.with_extension("part");
    let ok = std::fs::create_dir_all(file.parent().expect("cache file has a folder"))
        .and_then(|()| std::fs::write(&part, lz4_flex::block::compress_prepend_size(&data)))
        .and_then(|()| std::fs::rename(&part, file));
    if let Err(e) = ok {
        warn!("texture cache not written: {e}");
    }
}

/// Delete textures an older version of the game left in `dir`.
pub fn prune(dir: &Path) {
    let current = format!("v{VERSION}-");
    for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = f.file_name().to_string_lossy().into_owned();
        // Only names this module writes: v<number>-<kind>-<size>.lz4
        let ours = name.ends_with(".lz4") && name.strip_prefix('v').and_then(|n| n.split('-').next()).is_some_and(|n| n.parse::<u32>().is_ok());
        if ours && !name.starts_with(&current) {
            let _ = std::fs::remove_file(f.path());
        }
    }
}

/// Load a surface from the cache in `dir`, or paint it and remember it.
pub fn surface(kind: Kind, size: usize, dir: Option<&Path>, threads: usize) -> SurfaceMaps {
    // Facades carry sixty-four windows, so they get the full size.
    let atlas = matches!(kind, Kind::Signs | Kind::Plates);
    let n = if kind.is_facade() || atlas { size } else { (size / 2).max(256) };
    let file = dir.map(|d| cache_file(d, kind, n));
    let raw = file.as_deref().and_then(|f| read_cache(f, kind, n)).unwrap_or_else(|| {
        let r = paint(kind, n, threads);
        if let Some(f) = &file {
            write_cache(f, &r);
        }
        r
    });
    let clamp = atlas;
    SurfaceMaps {
        color: image(&raw.color, raw.n, true, clamp),
        normal: image(&raw.normal, raw.n, false, clamp),
        orm: image(&raw.orm, raw.n, false, clamp),
        glow: (!raw.glow.is_empty()).then(|| image(&raw.glow, raw.n, true, clamp)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Kind; 21] = [
        Kind::Frame, Kind::Crates, Kind::Net, Kind::Plates,
        Kind::Concrete, Kind::Glass, Kind::Brick, Kind::Panel, Kind::Paint, Kind::Cue, Kind::Steel, Kind::Duct, Kind::RoofLight, Kind::RoofDark,
        Kind::Asphalt, Kind::Sidewalk, Kind::Grass, Kind::Mat, Kind::Skylight, Kind::Solar, Kind::Signs,
    ];

    #[test]
    fn surfaces_have_detail_and_tile() {
        for k in ALL {
            let n = 128;
            let r = paint(k, n, 4);
            let row = |m: &[u8], y: usize| m[y * n * 4..(y + 1) * n * 4].to_vec();
            let differ = |a: &[u8], b: &[u8]| a.iter().zip(b).map(|(x, y)| x.abs_diff(*y) as f32).sum::<f32>() / a.len() as f32;
            let flat = r.color.chunks(4).all(|p| p == &r.color[..4]);
            assert!(!flat, "{k:?} is one flat colour");
            // The seam between repeats is no rougher than the texture itself.
            if !matches!(k, Kind::Signs | Kind::Plates) {
                let inside = (1..n).map(|y| differ(&row(&r.color, y), &row(&r.color, y - 1))).fold(0.0, f32::max);
                let seam = differ(&row(&r.color, 0), &row(&r.color, n - 1));
                assert!(seam <= inside * 1.3 + 1.0, "{k:?} top seam {seam} vs {inside}");
                let col = |x: usize| (0..n).flat_map(|y| r.color[(y * n + x) * 4..(y * n + x) * 4 + 4].to_vec()).collect::<Vec<u8>>();
                let inside = (1..n).map(|x| differ(&col(x), &col(x - 1))).fold(0.0, f32::max);
                let seam = differ(&col(0), &col(n - 1));
                assert!(seam <= inside * 1.3 + 1.0, "{k:?} side seam {seam} vs {inside}");
            }
            let up = r.normal.chunks(4).map(|p| p[2] as f32).sum::<f32>() / (n * n) as f32;
            assert!(up > 190.0, "{k:?} normals point sideways: {up}");
        }
    }

    #[test]
    fn noise_repeats_exactly_at_the_tile_edge() {
        let n = Noise::new(64, 5);
        for base in [4.0, 9.0, 12.0, 16.0, 128.0] {
            for k in 0..50 {
                let t = k as f32 * 0.0199;
                let e = 1e-5;
                assert!((n.fbm(0.0, t, base) - n.fbm(1.0 - e, t, base)).abs() < 0.02, "base {base}: side seam at {t}");
                assert!((n.fbm(t, 0.0, base) - n.fbm(t, 1.0 - e, base)).abs() < 0.02, "base {base}: top seam at {t}");
            }
        }
    }

    #[test]
    fn prune_removes_only_our_old_files() {
        let dir = std::env::temp_dir().join(format!("skyline-prune-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let new = format!("v{VERSION}-brick-512.lz4");
        for f in ["v0-brick-512.lz4", new.as_str(), "vacation-photo.lz4", "notes.txt"] {
            std::fs::write(dir.join(f), b"x").unwrap();
        }
        prune(&dir);
        let mut left: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
        left.sort();
        let mut want = vec!["notes.txt".to_string(), new, "vacation-photo.lz4".to_string()];
        want.sort();
        assert_eq!(left, want);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn windows_are_marked_and_some_are_lit() {
        for k in [Kind::Concrete, Kind::Glass, Kind::Brick, Kind::Panel, Kind::Frame] {
            let r = paint(k, 256, 4);
            let glass = r.orm.chunks(4).filter(|p| p[3] > 128).count() as f32 / (256.0 * 256.0);
            assert!((0.2..0.85).contains(&glass), "{k:?} is {glass} glass");
            let lit = r.orm.chunks(4).zip(r.glow.chunks(4)).filter(|(o, g)| o[3] > 128 && g[0] > 60).count();
            let wall = r.orm.chunks(4).zip(r.glow.chunks(4)).filter(|(o, g)| o[3] < 10 && g[0] > 10).count();
            assert!(lit > 1000 && wall == 0, "{k:?}: {lit} lit, {wall} glowing wall pixels");
        }
    }

    #[test]
    fn cache_returns_the_same_pixels_and_survives_damage() {
        let dir = std::env::temp_dir().join(format!("skyline-tex-{}", std::process::id()));
        let file = cache_file(&dir, Kind::Brick, 64);
        let a = paint(Kind::Brick, 64, 2);
        write_cache(&file, &a);
        let b = read_cache(&file, Kind::Brick, 64).expect("just written");
        assert!(a.color == b.color && a.normal == b.normal && a.orm == b.orm && a.glow == b.glow);
        std::fs::write(&file, b"not a texture").unwrap();
        assert!(read_cache(&file, Kind::Brick, 64).is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn every_brand_can_be_spelled() {
        for (name, line) in BRANDS.iter().map(|b| (b.0, b.1)).chain(PLATES.iter().map(|p| (p.0, p.1))) {
            assert!(name.chars().chain(line.chars()).all(|c| c == ' ' || c == ',' || glyph(c) != [0; 7]), "missing letter in {name} / {line}");
        }
    }
}
