//! Icons, drawn from distances to simple shapes: sharp at any size, white, and tinted
//! where they are used.

use bevy::asset::RenderAssetUsages;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Icon {
    /// The five places for gear.
    Glove,
    Hook,
    Wing,
    Boot,
    Flask,
    /// What there is to do.
    Watch,
    Parcel,
    Peak,
    Flame,
    Hand,
    Flag,
    Cap,
    /// How it went.
    Medal,
    Tick,
    Lock,
    Ghost,
    /// What menus lead to.
    Play,
    Globe,
    Link,
    Cog,
    Keys,
    Door,
    Power,
    Eye,
    Mouse,
    Monitor,
    Cloud,
    Speaker,
    Person,
    Back,
    Lens,
}

impl Icon {
    pub const ALL: [Icon; 31] = {
        use Icon::*;
        [Glove, Hook, Wing, Boot, Flask, Watch, Parcel, Peak, Flame, Hand, Flag, Cap, Medal, Tick, Lock, Ghost, Play, Globe, Link, Cog, Keys, Door, Power, Eye, Mouse, Monitor, Cloud, Speaker, Person, Back, Lens]
    };
}

/// Pixels across.
const N: usize = 96;

fn circle(p: Vec2, c: Vec2, r: f32) -> f32 {
    p.distance(c) - r
}

fn boxed(p: Vec2, c: Vec2, h: Vec2, round: f32) -> f32 {
    let q = (p - c).abs() - h + round;
    q.max(Vec2::ZERO).length() + q.max_element().min(0.0) - round
}

/// A stroke from `a` to `b`, `w` to either side.
fn line(p: Vec2, a: Vec2, b: Vec2, w: f32) -> f32 {
    let d = b - a;
    let t = ((p - a).dot(d) / d.length_squared().max(1e-6)).clamp(0.0, 1.0);
    p.distance(a + d * t) - w
}

/// Inside of corners listed one after another.
fn shape(p: Vec2, v: &[(f32, f32)]) -> f32 {
    let at = |i: usize| Vec2::new(v[i % v.len()].0, v[i % v.len()].1);
    let mut d = f32::MAX;
    let mut inside = false;
    for i in 0..v.len() {
        let (a, b) = (at(i), at(i + 1));
        d = d.min(line(p, a, b, 0.0));
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
    }
    if inside { -d } else { d }
}

fn join(all: &[f32]) -> f32 {
    all.iter().copied().fold(f32::MAX, f32::min)
}

/// Distance to an icon, x right and y down, from -1 to 1. Below zero is inside.
fn distance(i: Icon, p: Vec2) -> f32 {
    let v = Vec2::new;
    match i {
        Icon::Glove => {
            let fingers = [-0.42, -0.14, 0.14, 0.42].map(|x: f32| line(p, v(x, -0.10), v(x * 1.06, -0.62 - 0.13 * (1.0 - (x * 2.0).abs())), 0.115));
            let thumb = line(p, v(-0.44, 0.26), v(-0.78, -0.10), 0.12);
            let palm = boxed(p, v(0.0, 0.18), v(0.54, 0.34), 0.16);
            let cuff = boxed(p, v(0.0, 0.76), v(0.42, 0.13), 0.05);
            join(&[join(&fingers), thumb, palm, cuff])
        }
        Icon::Hook => {
            let shaft = line(p, v(0.0, -0.86), v(0.0, 0.30), 0.10);
            // Two claws, and the drum the cable is on.
            let ring = (circle(p, v(0.0, 0.18), 0.52).abs() - 0.10).max(-(p.y - 0.12));
            let tips = join(&[shape(p, &[(-0.78, 0.22), (-0.62, -0.18), (-0.38, 0.20)]), shape(p, &[(0.78, 0.22), (0.62, -0.18), (0.38, 0.20)])]);
            join(&[shaft, ring, tips, circle(p, v(0.0, -0.66), 0.22)]).max(-circle(p, v(0.0, -0.66), 0.09))
        }
        Icon::Wing => {
            let sail = shape(p, &[(0.0, -0.62), (0.92, 0.10), (0.56, 0.12), (0.40, 0.34), (0.20, 0.16), (0.0, 0.38), (-0.20, 0.16), (-0.40, 0.34), (-0.56, 0.12), (-0.92, 0.10)]);
            let rib = line(p, v(0.0, -0.52), v(0.0, 0.30), 0.035);
            join(&[sail.max(-rib), boxed(p, v(0.0, 0.62), v(0.13, 0.16), 0.05)])
        }
        Icon::Boot => {
            let leg = shape(p, &[(-0.46, -0.80), (0.10, -0.80), (0.14, -0.10), (0.72, 0.14), (0.80, 0.44), (-0.50, 0.44)]) - 0.03;
            let gap = (p.y - 0.30).abs() - 0.035;
            join(&[leg.max(-gap.max(-(p.x + 0.55))), boxed(p, v(0.14, 0.62), v(0.70, 0.10), 0.05)])
        }
        Icon::Flask => {
            let body = boxed(p, v(0.0, 0.12), v(0.40, 0.66), 0.16);
            let top = join(&[boxed(p, v(0.0, -0.68), v(0.30, 0.07), 0.03), line(p, v(0.10, -0.84), v(0.28, -0.84), 0.05)]);
            let bolt = shape(p, &[(0.10, -0.32), (-0.22, 0.20), (0.00, 0.20), (-0.10, 0.60), (0.22, 0.06), (0.00, 0.06)]);
            join(&[body.max(-bolt), top])
        }
        Icon::Watch => {
            let face = circle(p, v(0.0, 0.12), 0.68).abs() - 0.09;
            let hands = join(&[line(p, v(0.0, 0.12), v(0.0, -0.26), 0.065), line(p, v(0.0, 0.12), v(0.26, 0.26), 0.065)]);
            join(&[face, hands, boxed(p, v(0.0, -0.78), v(0.20, 0.09), 0.03), line(p, v(0.54, -0.56), v(0.68, -0.42), 0.075)])
        }
        Icon::Parcel => {
            let whole = boxed(p, v(0.0, 0.08), v(0.74, 0.66), 0.08);
            let seams = join(&[(p.y + 0.18).abs() - 0.045, ((p.x).abs() - 0.045).max(p.y + 0.18)]);
            let label = boxed(p, v(0.38, 0.46), v(0.20, 0.05), 0.02);
            whole.max(-seams).max(-label)
        }
        Icon::Peak => {
            let hill = shape(p, &[(-0.92, 0.70), (-0.20, -0.62), (0.16, 0.02), (0.36, -0.28), (0.92, 0.70)]);
            let snow = shape(p, &[(-0.42, -0.10), (-0.20, -0.28), (-0.06, -0.10), (0.02, -0.24), (0.00, -0.02), (-0.20, 0.10)]);
            hill.max(-snow)
        }
        Icon::Flame => {
            // Two drops, one cut from the other.
            let drop = |p: Vec2, c: Vec2, r: f32, tip: f32| {
                let q = p - c;
                let up = (-q.y / tip).clamp(0.0, 1.0);
                (q.x + 0.16 * r * (up * 3.0).sin()).hypot(if q.y > 0.0 { q.y } else { 0.0 }) - r * (1.0 - up * up).max(0.0).sqrt() * (1.0 - 0.35 * up)
            };
            let outer = drop(p, v(0.0, 0.28), 0.60, 1.20).max(-(p.y + 0.94));
            outer.max(-drop(p, v(0.03, 0.46), 0.27, 0.56))
        }
        Icon::Hand => {
            // Bare: the same hand as an outline, and nothing at the wrist.
            let d = distance(Icon::Glove, p * 1.02);
            (d.abs() - 0.055).max(p.y - 0.60)
        }
        Icon::Flag => {
            let pole = line(p, v(-0.60, -0.82), v(-0.60, 0.84), 0.075);
            let wave = 0.07 * ((p.x + 0.6) * 4.2).sin();
            let cloth = boxed(v(p.x, p.y - wave), v(0.12, -0.36), v(0.68, 0.40), 0.02);
            let (cx, cy) = (((p.x + 0.56) / 0.34).floor() as i32, ((p.y - wave + 0.76) / 0.267).floor() as i32);
            // Every other square is a hole.
            let hole = if (cx + cy) % 2 == 0 { -0.03 } else { 0.05 };
            join(&[pole, (circle(p, v(-0.60, -0.84), 0.11)), cloth.max(-(hole + 0.0) - 0.02 * (cloth > -0.09) as i32 as f32)])
        }
        Icon::Cap => {
            let board = shape(p, &[(0.0, -0.62), (0.96, -0.18), (0.0, 0.26), (-0.96, -0.18)]);
            let under = shape(p, &[(-0.52, 0.12), (0.0, 0.36), (0.52, 0.12), (0.52, 0.46), (0.0, 0.68), (-0.52, 0.46)]);
            join(&[board, under, line(p, v(0.78, -0.10), v(0.78, 0.44), 0.04), circle(p, v(0.78, 0.50), 0.10)])
        }
        Icon::Medal => {
            let ribbon = join(&[shape(p, &[(-0.56, -0.92), (-0.20, -0.92), (0.10, -0.22), (-0.20, -0.10)]), shape(p, &[(0.56, -0.92), (0.20, -0.92), (-0.10, -0.22), (0.20, -0.10)])]);
            let disc = circle(p, v(0.0, 0.32), 0.56);
            let star: Vec<(f32, f32)> = (0..10)
                .map(|k| {
                    let (a, r) = (k as f32 * std::f32::consts::PI / 5.0 - std::f32::consts::FRAC_PI_2, if k % 2 == 0 { 0.32 } else { 0.135 });
                    (a.cos() * r, 0.32 + a.sin() * r)
                })
                .collect();
            let rim = (circle(p, v(0.0, 0.32), 0.44)).abs() - 0.022;
            join(&[ribbon.max(-(disc - 0.05)), disc.max(-shape(p, &star)).max(-rim)])
        }
        Icon::Tick => join(&[line(p, v(-0.62, 0.06), v(-0.18, 0.50), 0.13), line(p, v(-0.18, 0.50), v(0.66, -0.48), 0.13)]),
        Icon::Lock => {
            let body = boxed(p, v(0.0, 0.32), v(0.54, 0.44), 0.10);
            let bow = (boxed(p, v(0.0, -0.26), v(0.34, 0.46), 0.34).abs() - 0.085).max(p.y - 0.0);
            join(&[body.max(-circle(p, v(0.0, 0.28), 0.12)).max(-line(p, v(0.0, 0.28), v(0.0, 0.52), 0.05)), bow])
        }
        Icon::Ghost => {
            // Somebody running who is not quite there: head, and three streaks for a body.
            let head = circle(p, v(0.34, -0.58), 0.20);
            let body = join(&[line(p, v(0.22, -0.26), v(-0.06, 0.24), 0.13), line(p, v(-0.06, 0.24), v(0.30, 0.44), 0.09), line(p, v(0.30, 0.44), v(0.22, 0.84), 0.08), line(p, v(-0.06, 0.24), v(-0.46, 0.62), 0.09), line(p, v(0.22, -0.20), v(0.62, 0.02), 0.075)]);
            let trail = join(&[line(p, v(-0.88, -0.36), v(-0.30, -0.36), 0.045), line(p, v(-0.96, -0.04), v(-0.42, -0.04), 0.045), line(p, v(-0.88, 0.28), v(-0.52, 0.28), 0.045)]);
            join(&[head, body, trail])
        }
        Icon::Play => shape(p, &[(-0.46, -0.66), (0.70, 0.0), (-0.46, 0.66)]) - 0.10,
        Icon::Globe => {
            let round = circle(p, Vec2::ZERO, 0.78);
            let lines = join(&[p.x.abs() - 0.045, p.y.abs() - 0.045, (v(p.x * 2.1, p.y).length() - 0.74).abs() * 0.6 - 0.045]);
            join(&[round.abs() - 0.075, lines.max(round)])
        }
        Icon::Link => {
            // Two rings of a chain.
            let turned = Vec2::from_angle(0.785).rotate(p);
            let ring = |x: f32| boxed(turned, v(x, 0.0), v(0.44, 0.27), 0.27).abs() - 0.085;
            join(&[ring(-0.40).max(turned.x - 0.02), ring(0.40).max(-turned.x - 0.02), line(turned, v(-0.26, 0.0), v(0.26, 0.0), 0.085)])
        }
        Icon::Cog => {
            let teeth = (0..8).map(|k| {
                let d = Vec2::from_angle(k as f32 * std::f32::consts::FRAC_PI_4);
                line(p, d * 0.5, d * 0.80, 0.135)
            });
            teeth.fold(circle(p, Vec2::ZERO, 0.62), f32::min).max(-circle(p, Vec2::ZERO, 0.27))
        }
        Icon::Keys => {
            let board = boxed(p, Vec2::ZERO, v(0.92, 0.56), 0.13).abs() - 0.07;
            let dots = (0..8).map(|k| boxed(p, v(-0.54 + (k % 4) as f32 * 0.36, -0.24 + (k / 4) as f32 * 0.24), v(0.075, 0.065), 0.02));
            dots.fold(board, f32::min).min(line(p, v(-0.34, 0.27), v(0.34, 0.27), 0.065))
        }
        Icon::Door => {
            let frame = (boxed(p, v(-0.20, 0.0), v(0.52, 0.80), 0.08).abs() - 0.08).max(-boxed(p, v(0.40, 0.0), v(0.40, 0.30), 0.0));
            join(&[frame, line(p, v(-0.12, 0.0), v(0.80, 0.0), 0.085), line(p, v(0.80, 0.0), v(0.52, -0.28), 0.085), line(p, v(0.80, 0.0), v(0.52, 0.28), 0.085)])
        }
        Icon::Power => join(&[(circle(p, v(0.0, 0.08), 0.66).abs() - 0.09).max(-shape(p, &[(0.0, 0.08), (-0.52, -0.92), (0.52, -0.92)])), line(p, v(0.0, -0.78), v(0.0, -0.02), 0.09)]),
        Icon::Eye => {
            let lid = (circle(p, v(0.0, 0.56), 1.10)).max(circle(p, v(0.0, -0.56), 1.10));
            join(&[lid.abs() - 0.07, circle(p, Vec2::ZERO, 0.27)])
        }
        Icon::Mouse => join(&[boxed(p, Vec2::ZERO, v(0.48, 0.80), 0.46).abs() - 0.08, line(p, v(0.0, -0.44), v(0.0, -0.16), 0.085)]),
        Icon::Monitor => join(&[boxed(p, v(0.0, -0.14), v(0.88, 0.56), 0.10).abs() - 0.08, line(p, v(0.0, 0.42), v(0.0, 0.76), 0.10), line(p, v(-0.36, 0.78), v(0.36, 0.78), 0.08)]),
        Icon::Cloud => join(&[circle(p, v(-0.42, 0.16), 0.36), circle(p, v(0.04, -0.12), 0.50), circle(p, v(0.52, 0.18), 0.32), boxed(p, v(0.02, 0.34), v(0.78, 0.20), 0.18)]),
        Icon::Speaker => {
            let horn = shape(p, &[(-0.84, -0.24), (-0.50, -0.24), (-0.06, -0.62), (-0.06, 0.62), (-0.50, 0.24), (-0.84, 0.24)]) - 0.04;
            let wave = |r: f32| ((circle(p, v(-0.06, 0.0), r)).abs() - 0.07).max(0.55 * p.y.abs() - (p.x + 0.06) * 0.8);
            join(&[horn, wave(0.42), wave(0.76)])
        }
        Icon::Person => join(&[circle(p, v(0.0, -0.42), 0.36), boxed(p, v(0.0, 0.62), v(0.62, 0.50), 0.44).max(p.y - 0.80)]),
        Icon::Back => join(&[line(p, v(-0.70, 0.0), v(0.72, 0.0), 0.10), line(p, v(-0.70, 0.0), v(-0.18, -0.50), 0.10), line(p, v(-0.70, 0.0), v(-0.18, 0.50), 0.10)]),
        Icon::Lens => join(&[circle(p, v(-0.16, -0.16), 0.52).abs() - 0.09, line(p, v(0.24, 0.24), v(0.74, 0.74), 0.115)]),
    }
}

fn draw(i: Icon) -> Image {
    let mut data = Vec::with_capacity(N * N * 4);
    // A little room round it, and an edge one and a half pixels soft.
    let scale = 2.12 / N as f32;
    for y in 0..N {
        for x in 0..N {
            let p = Vec2::new(x as f32 + 0.5 - N as f32 * 0.5, y as f32 + 0.5 - N as f32 * 0.5) * scale;
            let a = (0.5 - distance(i, p) / (scale * 1.5)).clamp(0.0, 1.0);
            data.extend([255, 255, 255, (a * 255.0) as u8]);
        }
    }
    Image::new(Extent3d { width: N as u32, height: N as u32, depth_or_array_layers: 1 }, TextureDimension::D2, data, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD)
}

#[derive(Resource, Default)]
pub struct Icons(HashMap<Icon, Handle<Image>>);

impl Icons {
    /// An icon as part of a page.
    pub fn at(&self, i: Icon, size: f32, color: Color) -> impl Bundle {
        (ImageNode { image: self.0.get(&i).cloned().unwrap_or_default(), color, ..default() }, Node { width: px(size), height: px(size), flex_shrink: 0.0, ..default() }, Pickable::IGNORE)
    }
}

pub fn setup(mut icons: ResMut<Icons>, mut images: ResMut<Assets<Image>>) {
    icons.0 = Icon::ALL.into_iter().map(|i| (i, images.add(draw(i)))).collect();
}

/// Medals have colours of their own.
pub fn metal(m: shared::pace::Medal) -> Color {
    use shared::pace::Medal::*;
    match m {
        Bronze => Color::srgb(0.80, 0.50, 0.28),
        Silver => Color::srgb(0.78, 0.82, 0.88),
        Gold => Color::srgb(1.0, 0.78, 0.26),
        Master => Color::srgb(0.42, 0.95, 0.90),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_fills_its_square_and_no_two_are_alike() {
        let area = |i: Icon| {
            let all = N * N;
            (0..all).filter(|k| distance(i, (Vec2::new((k % N) as f32, (k / N) as f32) / N as f32 - 0.5) * 2.12) < 0.0).collect::<Vec<_>>()
        };
        let areas: Vec<Vec<usize>> = Icon::ALL.iter().map(|i| area(*i)).collect();
        for (i, a) in Icon::ALL.iter().zip(&areas) {
            let share = a.len() as f32 / (N * N) as f32;
            assert!((0.08..0.62).contains(&share), "{i:?} covers {share}");
            // It reaches near both ends of at least one direction.
            let (lo, hi) = a.iter().fold((N, 0), |r, k| (r.0.min(k / N), r.1.max(k / N)));
            assert!(hi - lo > N / 2, "{i:?} is flat: {lo}..{hi}");
        }
        for (k, a) in areas.iter().enumerate() {
            for b in &areas[k + 1..] {
                let same = a.iter().filter(|x| b.binary_search(x).is_ok()).count();
                assert!((same as f32) < 0.9 * a.len().max(b.len()) as f32);
            }
        }
    }
}
