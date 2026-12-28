//! What gloves and arm tools are made of, once for both the arms seen from inside
//! and the runner seen from outside.
//!
//! Arm space: +Y runs from the elbow to the fingertips with the wrist at 0.13 and the
//! knuckles at 0.24, +Z is the back of the hand, metres.

use crate::sculpt::{Ring, band, chamfered, joined, loft, mirrored, sweep, tailored};
use bevy::prelude::*;
use shared::loadout::{ACCENTS, Glove, Item, LeftGear, Loadout, skin};
use shared::progress::MAX_LEVEL;
use std::f32::consts::{FRAC_PI_2, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    Cube,
    Rod,
    Ring,
    Ball,
    Pill,
    Cone,
}

/// A unit cylinder with its rims taken off.
pub fn rod() -> Mesh {
    let (r, h, b) = (0.5f32, 0.5f32, 0.035f32);
    loft_exact(&[(-h, r - b), (-h + b * 0.6, r), (h - b * 0.6, r), (h, r - b)], 24)
}

/// A turned shape through exactly these heights and radii, edges kept sharp.
fn loft_exact(rings: &[(f32, f32)], sides: usize) -> Mesh {
    let (mut pos, mut nor, mut uv, mut idx) = (Vec::new(), Vec::new(), Vec::new(), Vec::<u32>::new());
    let mut ring = |y: f32, r: f32, slope: Vec2| {
        for s in 0..=sides {
            let a = s as f32 / sides as f32 * TAU;
            pos.push([a.sin() * r, y, a.cos() * r]);
            nor.push(Vec3::new(a.sin() * slope.x, slope.y, a.cos() * slope.x).normalize_or(Vec3::Y).to_array());
            uv.push([s as f32 / sides as f32 * TAU * 0.5, y]);
        }
    };
    let n = sides as u32 + 1;
    let mut count = 0;
    let mut strip = |a: u32| {
        for s in 0..sides as u32 {
            idx.extend([a + s, a + s + 1, a + n + s, a + s + 1, a + n + s + 1, a + n + s]);
        }
    };
    let ends = [(rings[0], -1.0f32), (rings[rings.len() - 1], 1.0)];
    ring(ends[0].0.0, 0.0001, Vec2::new(0.0, -1.0));
    ring(ends[0].0.0, ends[0].0.1, Vec2::new(0.0, -1.0));
    strip(count);
    count += 2 * n;
    for w in rings.windows(2) {
        let d = Vec2::new(w[1].1 - w[0].1, w[1].0 - w[0].0);
        let slope = Vec2::new(d.y, -d.x);
        ring(w[0].0, w[0].1, slope);
        ring(w[1].0, w[1].1, slope);
        strip(count);
        count += 2 * n;
    }
    ring(ends[1].0.0, ends[1].0.1, Vec2::new(0.0, 1.0));
    ring(ends[1].0.0, 0.0001, Vec2::new(0.0, 1.0));
    strip(count);
    let tan = vec![[1.0f32, 0.0, 0.0, 1.0]; pos.len()];
    Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList, bevy::asset::RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, tan)
        .with_inserted_indices(bevy::mesh::Indices::U32(idx))
}

/// A hand in arm space, half closed as when running, in the parts that take different
/// materials.
pub struct Hand {
    pub palm: Mesh,
    pub digits: Mesh,
    /// Shells over the first joints of the fingers.
    pub guards: Mesh,
    /// Grip on the inside.
    pub pads: Mesh,
}

/// `side` is -1 for the left hand, 1 for the right: the thumb is on the inside.
pub fn hand(side: f32) -> Hand {
    // Built as a right hand with the thumb toward -X.
    let palm: &[Ring] = &[(0.126, 0.029, 0.024, 0.000), (0.146, 0.033, 0.0235, 0.001), (0.176, 0.040, 0.0225, 0.002), (0.208, 0.0435, 0.0205, 0.003), (0.232, 0.0425, 0.0170, 0.003), (0.246, 0.0370, 0.0120, 0.001)];
    let ball = sweep(&[(Vec3::new(-0.014, 0.138, -0.006), 0.012, 0.012), (Vec3::new(-0.026, 0.160, -0.013), 0.0175, 0.0165), (Vec3::new(-0.038, 0.186, -0.018), 0.0155, 0.0150), (Vec3::new(-0.044, 0.202, -0.021), 0.012, 0.012)], Vec3::X, 16, 2.0);
    let heel = sweep(&[(Vec3::new(0.018, 0.142, -0.007), 0.010, 0.010), (Vec3::new(0.026, 0.172, -0.012), 0.0145, 0.0125), (Vec3::new(0.030, 0.206, -0.010), 0.011, 0.010)], Vec3::X, 14, 2.0);
    let (mut digits, mut guards, mut pads) = (Vec::new(), Vec::new(), Vec::new());
    for f in 0..4 {
        let k = f as f32 - 1.5;
        // Thumb side first: the middle finger is the longest, the little one curls more.
        let (len, thick, curl) = [(0.95, 1.0, 0.0), (1.04, 1.03, 0.02), (1.0, 0.99, 0.06), (0.82, 0.88, 0.14)][f];
        let mut p = Vec3::new(k * 0.0212, 0.232, 0.003);
        let fan = k * 0.035;
        let mut path = vec![(p - Vec3::Y * 0.010, 0.0112 * thick, 0.0108 * thick)];
        for (j, (l, a, r)) in [(0.040, -0.42, [0.0114, 0.0100, 0.0109]), (0.027, -1.32, [0.0109, 0.0093, 0.0101]), (0.021, -2.12, [0.0098, 0.0088, 0.0068])].into_iter().enumerate() {
            let a = a - curl * (j as f32 + 1.0);
            let d = Vec3::new(fan * (1.0 - j as f32 * 0.6), a.cos(), a.sin()).normalize();
            let out = Vec3::new(0.0, -a.sin(), a.cos());
            let l = l * len;
            // Thick at the knuckles, thin between them.
            path.push((p + d * l * 0.06 + out * 0.0006, r[0] * thick, r[0] * thick * 0.98));
            path.push((p + d * l * 0.52, r[1] * thick, r[1] * thick * 0.96));
            if j < 2 {
                let (w, t) = ([0.0094, 0.0084][j] * thick, 0.0034);
                let lift = out * (r[1] * thick * 0.86);
                guards.push(sweep(&[(p + d * l * 0.20 + lift, w * 0.72, t * 0.7), (p + d * l * 0.38 + lift * 1.06, w, t), (p + d * l * 0.72 + lift * 1.04, w * 0.96, t), (p + d * l * 0.88 + lift, w * 0.66, t * 0.7)], Vec3::X, 12, 3.0));
            }
            let under = -out * (r[1] * thick * 0.80);
            pads.push(sweep(&[(p + d * l * 0.26 + under, 0.0060 * thick, 0.0022), (p + d * l * 0.55 + under * 1.06, 0.0072 * thick, 0.0028), (p + d * l * 0.82 + under, 0.0058 * thick, 0.0020)], Vec3::X, 10, 3.0));
            p += d * l;
            if j == 2 {
                path.push((p - d * l * 0.10, r[2] * thick, r[2] * thick * 0.92));
                path.push((p, 0.0030, 0.0030));
            }
        }
        digits.push(sweep(&path, Vec3::X, 14, 2.15));
    }
    // The thumb lies across the first two fingers.
    let thumb = [(Vec3::new(-0.036, 0.176, -0.015), 0.0140, 0.0135), (Vec3::new(-0.047, 0.200, -0.024), 0.0128, 0.0122), (Vec3::new(-0.0485, 0.222, -0.038), 0.0112, 0.0106), (Vec3::new(-0.0455, 0.233, -0.050), 0.0120, 0.0110), (Vec3::new(-0.0370, 0.238, -0.063), 0.0110, 0.0095), (Vec3::new(-0.0290, 0.237, -0.072), 0.0070, 0.0062), (Vec3::new(-0.0262, 0.236, -0.0745), 0.0025, 0.0025)];
    digits.push(sweep(&thumb, Vec3::new(0.7, 0.0, 0.7), 14, 2.1));
    guards.push(sweep(&[(Vec3::new(-0.0555, 0.203, -0.0165), 0.0060, 0.0026), (Vec3::new(-0.0590, 0.216, -0.0260), 0.0085, 0.0034), (Vec3::new(-0.0565, 0.230, -0.0385), 0.0070, 0.0028)], Vec3::new(0.35, 0.3, 0.9), 12, 3.0));
    let flat = |x: f32, y: f32, z: f32, s: [f32; 3], turn: f32| chamfered(0.18).transformed_by(Transform::from_xyz(x, y, z).with_rotation(Quat::from_rotation_z(turn)).with_scale(s.into()));
    pads.extend([flat(0.004, 0.214, -0.0165, [0.066, 0.020, 0.007], 0.0), flat(0.024, 0.178, -0.0215, [0.020, 0.046, 0.007], -0.12), flat(-0.028, 0.170, -0.0290, [0.018, 0.034, 0.006], 0.42)]);
    let mut h = Hand { palm: joined([loft(palm, 26, 2.6), ball, heel]), digits: joined(digits), guards: joined(guards), pads: joined(pads) };
    if side < 0.0 {
        h = Hand { palm: mirrored(&h.palm), digits: mirrored(&h.digits), guards: mirrored(&h.guards), pads: mirrored(&h.pads) };
    }
    h
}

/// Sleeve of the own arm in arm space, elbow to wrist, with the creases cloth gets
/// there; and its cuff and trim.
pub fn sleeve() -> (Mesh, Mesh) {
    let arm: &[Ring] = &[
        (-0.450, 0.050, 0.047, 0.0), (-0.330, 0.052, 0.049, 0.0), (-0.255, 0.0515, 0.0485, 0.001), (-0.215, 0.0480, 0.0460, 0.002), (-0.196, 0.0515, 0.0490, 0.001), (-0.172, 0.0480, 0.0455, 0.0),
        (-0.150, 0.0505, 0.0475, -0.001), (-0.100, 0.0480, 0.0450, 0.0), (-0.030, 0.0440, 0.0415, 0.0), (0.035, 0.0395, 0.0370, 0.0), (0.062, 0.0375, 0.0350, 0.001), (0.078, 0.0395, 0.0370, 0.0), (0.096, 0.0365, 0.0340, 0.0),
    ];
    let ribs = (0..5).map(|k| band((0.094 + k as f32 * 0.0062, 0.0995 + k as f32 * 0.0062), (0.0365, 0.0340), 0.0062, (0.0, TAU), 0.0));
    let seam = sweep(&[(Vec3::new(0.050, -0.30, 0.0), 0.0016, 0.0016), (Vec3::new(0.0485, -0.10, 0.0), 0.0016, 0.0016), (Vec3::new(0.0400, 0.035, 0.0), 0.0016, 0.0016), (Vec3::new(0.0380, 0.090, 0.0), 0.0016, 0.0016)], Vec3::Z, 6, 2.0);
    let tab = chamfered(0.16).transformed_by(Transform::from_xyz(0.0, 0.108, 0.0385).with_scale(Vec3::new(0.034, 0.018, 0.006)));
    // Another cloth along the inside, from the elbow to the wrist.
    let cloth = tailored(loft(arm, 56, 2.15), |p, n| n.z > 0.30 && p.y > -0.31 && p.y < 0.070);
    (cloth, joined(ribs.chain([seam.clone(), mirrored(&seam), tab])))
}

/// Which material a part takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paint {
    Base,
    Trim,
    Glow,
    Dark,
    Steel,
    /// A charge light: lit while more than this many are left.
    Pip(u8),
    /// Something in reach to fire at.
    Lock,
    /// One of the rail's five coils: they fill up as it recovers.
    Coil(u8),
}

#[derive(Clone, Copy, Debug)]
pub struct Piece {
    pub form: Form,
    pub paint: Paint,
    pub tf: Transform,
}

fn at(form: Form, paint: Paint, p: [f32; 3], s: [f32; 3]) -> Piece {
    Piece { form, paint, tf: Transform::from_translation(p.into()).with_scale(s.into()) }
}
fn turned(form: Form, paint: Paint, p: [f32; 3], r: Quat, s: [f32; 3]) -> Piece {
    Piece { form, paint, tf: Transform::from_translation(p.into()).with_rotation(r).with_scale(s.into()) }
}

/// How far up the ladder a glove is, 0 for bare hands to 13. An adaptive one climbs it
/// with its owner.
pub fn rank(g: Glove, level: u32) -> usize {
    match g {
        Glove::Adaptive => 1 + (level.clamp(1, MAX_LEVEL) - 1) as usize * 12 / (MAX_LEVEL - 1) as usize,
        g if g.is_tool() => 2,
        g => Glove::ALL.iter().position(|a| *a == g).unwrap_or(0),
    }
}

/// Colours and finish of a glove: base, trim, glow, roughness, metal.
pub struct Finish {
    pub base: [f32; 3],
    pub trim: [f32; 3],
    pub glow: [f32; 3],
    pub rough: f32,
    pub metal: f32,
    /// How bright the lit parts are, and how much of that the whole glove takes on.
    pub light: f32,
    pub wash: f32,
}

/// Linear colour of one of the accent hues.
pub fn accent(i: u8) -> [f32; 3] {
    let c = Color::hsl(i as f32 / ACCENTS as f32 * 360.0, 0.95, 0.55).to_linear();
    [c.red, c.green, c.blue]
}

pub fn finish(l: &Loadout) -> Finish {
    let s = skin(l.glove_skin);
    let own = accent(l.accent);
    let (base, trim, rough, metal) = match l.glove {
        // Black rubber is black rubber.
        Glove::Obsidian => ([0.012, 0.012, 0.015], s.trim, 0.42, 0.0),
        Glove::Mastery => (s.base, [0.80, 0.82, 0.85], 0.58, 0.0),
        Glove::Custom => (own, [0.04, 0.04, 0.05], 0.50, 0.0),
        Glove::Prime => (s.base, s.trim, 0.38, 0.25),
        Glove::Twin => (s.base, [0.02, 0.03, 0.10], 0.34, 0.35),
        Glove::Luxe => (s.base, [0.62, 0.42, 0.20], 0.70, 0.0),
        Glove::Aegis => (s.base, [0.50, 0.53, 0.58], 0.32, 0.55),
        Glove::Radiant => (s.base, s.trim, 0.26, 0.45),
        Glove::Gilded => ([0.78, 0.46, 0.08], [0.05, 0.04, 0.03], 0.24, 0.92),
        Glove::Celestial => ([0.018, 0.022, 0.110], [0.30, 0.34, 0.60], 0.28, 0.50),
        Glove::CyberArm => ([0.16, 0.17, 0.20], s.base, 0.30, 0.85),
        _ => (s.base, s.trim, 0.60, 0.0),
    };
    let lit = l.glowing || l.cycle > 0;
    Finish { base, trim, glow: if lit { own } else { s.glow }, rough, metal, light: if lit { 5.0 } else { 2.6 }, wash: if l.glowing { 0.55 } else { 0.0 } }
}

/// Everything on a glove beyond palm and fingers.
pub fn glove(g: Glove, level: u32) -> Vec<Piece> {
    use Form::*;
    use Paint::*;
    let r = rank(g, level);
    let mut v = Vec::new();
    if r == 0 || g == Glove::CyberArm {
        return v;
    }
    let root = |f: i32| (f as f32 - 1.5) * 0.0205;
    // Cuff.
    v.push(at(Rod, Base, [0.0, 0.138, 0.0], [0.086, 0.050, 0.076]));
    v.push(at(Rod, Trim, [0.0, 0.116, 0.0], [0.090, 0.010, 0.080]));
    if r >= 2 {
        // A guard over each finger root.
        v.extend((0..4).map(|f| turned(Cube, Trim, [root(f), 0.236, 0.018], Quat::from_rotation_x(-0.35), [0.0165, 0.022, 0.010])));
    }
    if g == Glove::Mastery {
        // Three bars: one for each boost.
        v.extend((0..3).map(|k| at(Cube, Glow, [0.0, 0.184 + k as f32 * 0.014, 0.0245], [0.040, 0.005, 0.004])));
    } else if g == Glove::Custom {
        v.push(at(Rod, Glow, [0.0, 0.152, 0.0], [0.088, 0.006, 0.078]));
        v.push(turned(Cube, Glow, [0.0, 0.200, 0.0245], Quat::from_rotation_z(FRAC_PI_2 * 0.5), [0.022, 0.022, 0.004]));
    }
    if r >= 5 {
        // Impact plate.
        v.push(at(Cube, Trim, [0.0, 0.200, 0.022], [0.056, 0.044, 0.010]));
        v.push(at(Cube, Base, [0.0, 0.200, 0.028], [0.030, 0.026, 0.006]));
    }
    if r >= 6 {
        v.extend((0..4).map(|f| turned(Cube, Trim, [root(f), 0.262, -0.004], Quat::from_rotation_x(-0.75), [0.0145, 0.024, 0.006])));
        v.extend([-0.022, 0.022].map(|x| at(Rod, Steel, [x, 0.158, 0.030], [0.006, 0.060, 0.006])));
    }
    if r == 7 {
        // Two stars.
        for x in [-0.014, 0.014] {
            v.extend([0.0, FRAC_PI_2 * 0.5].map(|a| turned(Cube, Glow, [x, 0.200, 0.0325], Quat::from_rotation_z(a), [0.012, 0.012, 0.003])));
        }
    }
    if r == 8 {
        // Stitches.
        v.extend((0..6).map(|k| at(Cube, Glow, [-0.030 + k as f32 * 0.012, 0.226, 0.024], [0.006, 0.002, 0.003])));
        v.extend((0..6).map(|k| at(Cube, Glow, [-0.030 + k as f32 * 0.012, 0.174, 0.024], [0.006, 0.002, 0.003])));
    }
    if r >= 9 {
        v.push(at(Ring, Trim, [0.0, 0.126, 0.0], [0.098, 0.070, 0.088]));
    }
    if r >= 10 {
        // Plated knuckles.
        v.extend((0..4).map(|f| turned(Cube, Steel, [root(f), 0.244, 0.021], Quat::from_rotation_x(-0.45), [0.018, 0.018, 0.012])));
        v.push(at(Cube, Steel, [0.0, 0.158, 0.034], [0.050, 0.036, 0.008]));
    }
    if r >= 11 {
        v.push(at(Ring, Glow, [0.0, 0.108, 0.0], [0.094, 0.060, 0.084]));
        v.push(turned(Cube, Glow, [0.0, 0.200, 0.032], Quat::from_rotation_z(FRAC_PI_2 * 0.5), [0.015, 0.015, 0.004]));
        v.extend([-0.030, 0.030].map(|x| at(Cube, Glow, [x, 0.200, 0.026], [0.0035, 0.046, 0.005])));
        v.extend((0..4).map(|f| at(Cube, Glow, [root(f), 0.232, 0.0265], [0.010, 0.0035, 0.003])));
    }
    if g == Glove::Celestial {
        // A handful of stars.
        v.extend([(-0.018, 0.186, 0.7), (0.012, 0.178, 1.0), (0.020, 0.212, 0.6), (-0.008, 0.222, 0.9), (0.0, 0.142, 0.8), (-0.026, 0.146, 0.6)].map(|(x, y, k)| at(Ball, Glow, [x, y, 0.0335], [0.005 * k, 0.005 * k, 0.004])));
    }
    v
}

/// Tools worn on the right arm.
pub fn right_tool(g: Glove) -> Vec<Piece> {
    use Form::*;
    use Paint::*;
    let mut v = Vec::new();
    match g {
        Glove::AnchorHook => {
            // A launcher over the wrist with a three-clawed hook in it.
            v.extend([-0.10, 0.070].map(|y| at(Rod, Dark, [0.0, y, 0.0], [0.106, 0.024, 0.100])));
            v.push(at(Cube, Base, [0.0, -0.015, 0.060], [0.052, 0.200, 0.030]));
            v.push(at(Rod, Steel, [0.0, 0.060, 0.082], [0.034, 0.210, 0.034]));
            v.push(at(Ring, Glow, [0.0, 0.110, 0.082], [0.046, 0.034, 0.046]));
            v.push(at(Cone, Steel, [0.0, 0.196, 0.082], [0.020, 0.050, 0.020]));
            for k in 0..3 {
                let a = k as f32 / 3.0 * TAU;
                v.push(turned(Cube, Trim, [a.cos() * 0.018, 0.186, 0.082 + a.sin() * 0.018], Quat::from_rotation_y(-a) * Quat::from_rotation_z(-0.9), [0.007, 0.046, 0.009]));
            }
        }
        Glove::CyberArm => {
            // No sleeve left: plates over a steel core, down to the knuckles.
            v.push(at(Rod, Steel, [0.0, -0.020, 0.0], [0.074, 0.300, 0.070]));
            for (y, w) in [(-0.120, 0.106), (-0.030, 0.100), (0.055, 0.094)] {
                v.push(at(Pill, Base, [0.0, y, 0.004], [w, 0.036, w * 0.95]));
                v.push(at(Rod, Dark, [0.0, y + 0.044, 0.0], [w * 0.93, 0.008, w * 0.90]));
            }
            v.extend([-0.036, 0.036].map(|x| at(Rod, Steel, [x, 0.110, 0.020], [0.010, 0.090, 0.010])));
            v.push(at(Cube, Glow, [0.0, -0.010, 0.0515], [0.010, 0.240, 0.005]));
            v.push(at(Ring, Trim, [0.0, 0.140, 0.0], [0.082, 0.060, 0.074]));
            v.push(at(Cube, Base, [0.0, 0.200, 0.022], [0.070, 0.056, 0.012]));
            v.extend((0..4).map(|f| turned(Cube, Steel, [(f as f32 - 1.5) * 0.0205, 0.242, 0.018], Quat::from_rotation_x(-0.4), [0.018, 0.026, 0.014])));
            v.push(at(Cube, Glow, [0.0, 0.200, 0.0295], [0.030, 0.006, 0.003]));
        }
        Glove::VaultHook => {
            // A coil spring along the forearm that drives a claw over the fingers.
            v.extend([-0.140, 0.095].map(|y| at(Rod, Dark, [0.0, y, 0.0], [0.108, 0.020, 0.102])));
            v.extend((0..7).map(|k| turned(Ring, Steel, [0.0, -0.110 + k as f32 * 0.030, 0.066], Quat::from_rotation_x(0.12), [0.050, 0.060, 0.050])));
            v.push(at(Rod, Trim, [0.0, -0.010, 0.066], [0.020, 0.270, 0.020]));
            v.push(at(Cube, Base, [0.0, 0.140, 0.062], [0.050, 0.044, 0.040]));
            for x in [-0.018, 0.018] {
                v.push(turned(Cube, Trim, [x, 0.215, 0.066], Quat::from_rotation_x(-0.20), [0.012, 0.130, 0.014]));
                v.push(turned(Cube, Steel, [x, 0.286, 0.030], Quat::from_rotation_x(-1.30), [0.012, 0.070, 0.012]));
            }
            v.push(at(Rod, Glow, [0.0, 0.112, 0.066], [0.056, 0.008, 0.056]));
        }
        _ => {}
    }
    v
}

/// Tools for the left arm, but for the parts that move.
pub fn left_tool(g: LeftGear) -> Vec<Piece> {
    use Form::*;
    use Paint::*;
    let mut v = Vec::new();
    match g {
        LeftGear::MagRail => {
            // Clamped on fore and aft; a spine between two rails, five coils round them.
            for y in [-0.128, 0.078] {
                v.push(at(Rod, Dark, [0.0, y, 0.0], [0.108, 0.030, 0.102]));
                v.push(at(Rod, Trim, [0.0, y + 0.011, 0.0], [0.1105, 0.005, 0.1045]));
                v.extend([-0.050, 0.050].map(|x| turned(Rod, Steel, [x, y, 0.022], Quat::from_rotation_z(FRAC_PI_2), [0.012, 0.012, 0.012])));
            }
            v.push(at(Cube, Dark, [0.0, -0.020, 0.0535], [0.058, 0.262, 0.016]));
            v.push(at(Cube, Base, [0.0, -0.020, 0.0610], [0.030, 0.250, 0.010]));
            for x in [-0.0215f32, 0.0215] {
                v.push(at(Cube, Base, [x, 0.012, 0.0740], [0.0135, 0.345, 0.0210]));
                v.push(at(Cube, Steel, [x, 0.012, 0.0860], [0.0075, 0.350, 0.0050]));
                v.push(at(Cube, Glow, [x * 0.62, 0.012, 0.0740], [0.0020, 0.330, 0.0080]));
                // Forked ends past the wrist.
                v.push(turned(Cube, Steel, [x * 1.20, 0.196, 0.0750], Quat::from_rotation_z(-x * 8.0), [0.0100, 0.046, 0.0150]));
                v.push(turned(Cube, Trim, [x * 1.45, 0.205, 0.0750], Quat::from_rotation_z(-x * 8.0), [0.0040, 0.036, 0.0200]));
                // Lines from the capacitors.
                v.push(turned(Rod, Steel, [x * 1.7, -0.128, 0.0800], Quat::from_rotation_z(x * 6.0), [0.0060, 0.070, 0.0060]));
            }
            for k in 0..5u8 {
                let y = -0.092 + k as f32 * 0.054;
                v.push(at(Ring, Coil(k), [0.0, y, 0.0740], [0.0640, 0.0550, 0.0400]));
                v.push(at(Ring, Dark, [0.0, y + 0.0085, 0.0740], [0.0650, 0.0400, 0.0410]));
                v.push(at(Ring, Dark, [0.0, y - 0.0085, 0.0740], [0.0650, 0.0400, 0.0410]));
            }
            // Two capacitors across the elbow end, and fins between them.
            for (y, d) in [(-0.158, 0.040), (-0.196, 0.034)] {
                v.push(turned(Rod, Base, [0.0, y, 0.0660], Quat::from_rotation_z(FRAC_PI_2), [d, 0.074, d]));
                v.extend([-0.0385, 0.0385].map(|x| turned(Rod, Steel, [x, y, 0.0660], Quat::from_rotation_z(FRAC_PI_2), [d * 0.86, 0.008, d * 0.86])));
                v.push(turned(Rod, Glow, [0.0, y, 0.0660], Quat::from_rotation_z(FRAC_PI_2), [d * 1.03, 0.007, d * 1.03]));
            }
            v.extend((0..4).map(|k| at(Cube, Trim, [-0.0225 + k as f32 * 0.015, -0.177, 0.0550], [0.003, 0.050, 0.020])));
        }
        LeftGear::Grappler => {
            // A launcher in a housing, the drum behind it, a sight on top.
            for y in [-0.120, 0.072] {
                v.push(at(Rod, Dark, [0.0, y, 0.0], [0.107, 0.028, 0.101]));
                v.push(at(Rod, Trim, [0.0, y - 0.010, 0.0], [0.1095, 0.005, 0.1035]));
            }
            v.push(at(Cube, Base, [0.0, 0.004, 0.0560], [0.054, 0.150, 0.026]));
            v.push(at(Cube, Dark, [0.0, 0.030, 0.0680], [0.042, 0.110, 0.022]));
            for x in [-1.0f32, 1.0] {
                // Cheeks that hold the drum, with their bolts.
                v.push(at(Cube, Base, [x * 0.0310, -0.074, 0.0800], [0.008, 0.092, 0.066]));
                v.push(turned(Rod, Trim, [x * 0.0365, -0.074, 0.0900], Quat::from_rotation_z(FRAC_PI_2), [0.044, 0.004, 0.044]));
                v.push(turned(Rod, Steel, [x * 0.0390, -0.074, 0.0900], Quat::from_rotation_z(FRAC_PI_2), [0.016, 0.006, 0.016]));
                v.push(at(Rod, Steel, [x * 0.0205, 0.082, 0.0720], [0.0080, 0.130, 0.0080]));
                v.push(turned(Cube, Trim, [x * 0.0290, 0.010, 0.0640], Quat::from_rotation_y(x * 0.5), [0.006, 0.100, 0.020]));
            }
            // Barrel, muzzle, and the cable running into it.
            v.push(at(Rod, Steel, [0.0, 0.082, 0.0820], [0.0300, 0.150, 0.0300]));
            v.extend((0..4).map(|k| at(Rod, Dark, [0.0, 0.040 + k as f32 * 0.020, 0.0820], [0.0345, 0.008, 0.0345])));
            v.push(at(Rod, Trim, [0.0, 0.156, 0.0820], [0.0400, 0.018, 0.0400]));
            v.push(at(Ring, Glow, [0.0, 0.140, 0.0820], [0.0420, 0.0300, 0.0420]));
            v.push(turned(Rod, Dark, [0.0, -0.020, 0.1000], Quat::from_rotation_x(-0.18), [0.0050, 0.080, 0.0050]));
            // The light that says it would hold, and the one for the shot in the air.
            v.push(at(Cube, Dark, [0.0, 0.052, 0.1010], [0.0180, 0.034, 0.0120]));
            v.push(at(Ball, Lock, [0.0, 0.058, 0.1075], [0.0110, 0.0110, 0.0070]));
            v.push(at(Cube, Pip(0), [0.0, 0.042, 0.1070], [0.0110, 0.0060, 0.0030]));
        }
        LeftGear::Pulse => {
            // A drum round the forearm with vents, pistons to a nozzle over the knuckles.
            v.push(at(Rod, Base, [0.0, -0.030, 0.0], [0.118, 0.150, 0.110]));
            for y in [-0.112, 0.052] {
                v.push(at(Rod, Trim, [0.0, y, 0.0], [0.130, 0.018, 0.122]));
                v.push(at(Rod, Dark, [0.0, y + if y > 0.0 { 0.016 } else { -0.016 }, 0.0], [0.116, 0.016, 0.108]));
            }
            v.push(at(Ring, Glow, [0.0, 0.034, 0.0], [0.122, 0.070, 0.114]));
            for k in 0..7 {
                let a = -1.35 + k as f32 * 0.45;
                v.push(turned(Cube, Dark, [a.sin() * 0.0600, -0.036, a.cos() * 0.0565], Quat::from_rotation_y(a), [0.016, 0.096, 0.010]));
                v.push(turned(Cube, Glow, [a.sin() * 0.0610, -0.036, a.cos() * 0.0575], Quat::from_rotation_y(a), [0.004, 0.080, 0.010]));
            }
            // Two chambers on the back, each with its light.
            for (k, x) in [(0u8, -0.021f32), (1, 0.021)] {
                v.push(at(Rod, Steel, [x, -0.016, 0.0700], [0.0290, 0.092, 0.0290]));
                v.push(at(Ball, Trim, [x, 0.032, 0.0700], [0.0290, 0.0220, 0.0290]));
                v.push(at(Rod, Pip(k), [x, -0.016, 0.0700], [0.0315, 0.0140, 0.0315]));
                v.push(at(Rod, Pip(k), [x, -0.044, 0.0700], [0.0315, 0.0060, 0.0315]));
            }
            for x in [-0.047, 0.047] {
                v.push(at(Rod, Dark, [x, 0.098, 0.026], [0.0180, 0.070, 0.0180]));
                v.push(at(Rod, Steel, [x, 0.160, 0.027], [0.0100, 0.110, 0.0100]));
            }
            v.push(at(Rod, Steel, [0.0, 0.230, 0.0280], [0.092, 0.024, 0.052]));
            v.push(at(Rod, Base, [0.0, 0.244, 0.0280], [0.098, 0.012, 0.058]));
            v.push(at(Ring, Trim, [0.0, 0.256, 0.0270], [0.100, 0.060, 0.060]));
            v.push(at(Rod, Glow, [0.0, 0.254, 0.0270], [0.070, 0.008, 0.038]));
            v.extend([-0.026, 0.0, 0.026].map(|x| at(Cube, Dark, [x, 0.258, 0.0270], [0.004, 0.006, 0.036])));
        }
        LeftGear::Clamp => {
            // Shells round the forearm, a pressure bottle, pistons to the claws.
            v.push(at(Pill, Base, [0.0, -0.030, 0.0060], [0.118, 0.084, 0.110]));
            v.push(at(Rod, Dark, [0.0, -0.128, 0.0030], [0.112, 0.030, 0.104]));
            v.push(at(Rod, Trim, [0.0, -0.110, 0.0030], [0.1145, 0.006, 0.1065]));
            v.push(at(Rod, Trim, [0.0, 0.080, 0.0040], [0.114, 0.024, 0.104]));
            v.push(at(Rod, Dark, [0.0, 0.097, 0.0040], [0.106, 0.014, 0.096]));
            for x in [-1.0f32, 1.0] {
                v.push(turned(Cube, Base, [x * 0.0475, -0.015, 0.0350], Quat::from_rotation_y(x * 0.75), [0.012, 0.150, 0.046]));
                v.push(turned(Cube, Trim, [x * 0.0535, -0.015, 0.0405], Quat::from_rotation_y(x * 0.75), [0.004, 0.120, 0.024]));
                v.push(at(Rod, Dark, [x * 0.0400, 0.020, 0.0640], [0.0190, 0.090, 0.0190]));
                v.push(at(Rod, Steel, [x * 0.0400, 0.086, 0.0630], [0.0100, 0.060, 0.0100]));
            }
            v.push(at(Pill, Steel, [0.0, -0.030, 0.0700], [0.034, 0.050, 0.034]));
            v.push(at(Rod, Trim, [0.0, -0.030, 0.0700], [0.0365, 0.010, 0.0365]));
            v.extend((0..3).map(|k| at(Cube, Glow, [0.0, 0.040 + k as f32 * 0.016, 0.0660], [0.030 - k as f32 * 0.006, 0.007, 0.006])));
            v.push(at(Cube, Dark, [0.0, 0.056, 0.0590], [0.044, 0.056, 0.012]));
        }
        LeftGear::Tether => {
            // Rope in coils round the forearm, and the snap hook it ends in.
            v.extend((0..6).map(|k| turned(Ring, if k % 3 == 1 { Trim } else { Base }, [0.0, -0.110 + k as f32 * 0.026, 0.0], Quat::from_rotation_z(0.06 * (k as f32 - 2.5)), [0.108, 0.140, 0.102])));
            v.push(at(Cube, Dark, [0.0, 0.080, 0.052], [0.040, 0.060, 0.016]));
            v.push(turned(Ring, Steel, [0.0, 0.140, 0.062], Quat::from_rotation_x(FRAC_PI_2), [0.044, 0.044, 0.066]));
            v.push(turned(Rod, Trim, [0.018, 0.140, 0.062], Quat::from_rotation_z(0.10), [0.008, 0.050, 0.008]));
            v.push(at(Cube, Glow, [0.0, 0.080, 0.0615], [0.024, 0.006, 0.004]));
        }
        LeftGear::IceAxe => {
            // Strapped along the forearm, pick beyond the knuckles.
            v.extend([-0.090, 0.075].map(|y| at(Rod, Dark, [0.0, y, 0.0], [0.106, 0.022, 0.100])));
            v.push(at(Rod, Steel, [0.0, 0.040, 0.076], [0.018, 0.400, 0.022]));
            v.extend((0..5).map(|k| at(Rod, Base, [0.0, -0.130 + k as f32 * 0.026, 0.076], [0.026, 0.018, 0.030])));
            v.push(at(Cube, Trim, [0.0, 0.246, 0.076], [0.024, 0.030, 0.040]));
            // The pick, bent down at its tip, and the adze behind it.
            v.push(turned(Cube, Steel, [0.0, 0.252, 0.020], Quat::from_rotation_x(0.12), [0.009, 0.026, 0.090]));
            v.push(turned(Cube, Steel, [0.0, 0.238, -0.044], Quat::from_rotation_x(0.45), [0.007, 0.018, 0.060]));
            v.push(turned(Cube, Steel, [0.0, 0.252, 0.118], Quat::from_rotation_x(-0.25), [0.044, 0.008, 0.050]));
            // One notch for each throw.
            v.extend((0..3).map(|k| at(Cube, Pip(k), [0.0, 0.020 + k as f32 * 0.022, 0.0885], [0.0110, 0.0110, 0.0040])));
            v.push(at(Cube, Lock, [0.0, 0.246, 0.0975], [0.012, 0.016, 0.003]));
        }
        LeftGear::Redirector => {
            // A dart of light between two vanes.
            v.push(at(Rod, Dark, [0.0, -0.060, 0.0], [0.108, 0.028, 0.102]));
            v.push(at(Rod, Trim, [0.0, 0.086, 0.0], [0.104, 0.014, 0.098]));
            v.push(at(Cube, Base, [0.0, 0.010, 0.056], [0.046, 0.180, 0.022]));
            for x in [-1.0f32, 1.0] {
                v.push(turned(Cube, Base, [x * 0.052, 0.020, 0.060], Quat::from_euler(EulerRot::ZXY, -x * 0.34, 0.0, x * 0.5), [0.008, 0.210, 0.056]));
                v.push(turned(Cube, Glow, [x * 0.067, 0.030, 0.078], Quat::from_euler(EulerRot::ZXY, -x * 0.34, 0.0, x * 0.5), [0.004, 0.190, 0.004]));
            }
            v.push(at(Cone, Pip(0), [0.0, 0.150, 0.066], [0.030, 0.090, 0.030]));
            v.push(at(Ring, Trim, [0.0, 0.112, 0.066], [0.050, 0.050, 0.050]));
            v.push(at(Rod, Steel, [0.0, 0.092, 0.066], [0.036, 0.030, 0.036]));
        }
        _ => {}
    }
    v
}

/// The moving parts of the same tools at rest, for the runner seen from outside.
pub fn left_at_rest(g: LeftGear) -> Vec<Piece> {
    use Form::*;
    use Paint::*;
    match g {
        LeftGear::Grappler => {
            let mut v = vec![at(Cone, Steel, [0.0, 0.196, 0.0820], [0.022, 0.046, 0.022]), turned(Rod, Steel, [0.0, -0.074, 0.0900], Quat::from_rotation_z(FRAC_PI_2), [0.060, 0.052, 0.060])];
            v.extend((0..3).map(|k| {
                let a = k as f32 / 3.0 * TAU;
                turned(Cube, Trim, [a.cos() * 0.014, 0.188, 0.0820 + a.sin() * 0.014], Quat::from_rotation_y(-a) * Quat::from_rotation_z(-0.7), [0.006, 0.034, 0.008])
            }));
            v
        }
        LeftGear::Clamp => [-0.036f32, 0.0, 0.036]
            .iter()
            .flat_map(|x| [at(Cube, Base, [*x, 0.163, 0.050], [0.022, 0.110, 0.022]), at(Cube, Trim, [*x, 0.163, 0.063], [0.012, 0.100, 0.005]), turned(Cube, Steel, [*x, 0.236, 0.032], Quat::from_rotation_x(-0.62), [0.018, 0.060, 0.018]), turned(Cube, Steel, [*x, 0.258, 0.0], Quat::from_rotation_x(-1.35), [0.012, 0.046, 0.012])])
            .collect(),
        _ => Vec::new(),
    }
}

/// A canopy: two skins that belly between their ribs, and the frame they are stretched
/// on. Nose toward -Z, two metres and a bit to either side.
pub fn canopy() -> (Mesh, Mesh) {
    const RIBS: usize = 5;
    // Leading and trailing edge, height and how much it bellies, by distance out.
    let edge = |s: f32| {
        let a = s.abs();
        (Vec3::new(s * 1.78, 0.20 * a + 0.05 * a * a, -0.72 + 1.18 * a.powf(1.25)), Vec3::new(s * 1.72, 0.17 * a + 0.05 * a * a, 0.46 + 0.26 * a))
    };
    let point = |s: f32, c: f32, side: f32| {
        let (front, back) = edge(s);
        let belly = (s.abs() * RIBS as f32 * std::f32::consts::PI).sin().abs();
        let camber = (c * std::f32::consts::PI).sin();
        front.lerp(back, c) + Vec3::Y * (camber * (0.055 + 0.050 * belly) + side * 0.007 * camber)
    };
    let (n, m) = (60usize, 10usize);
    let skin = |side: f32| {
        let mut rows = Vec::new();
        for i in 0..=n {
            rows.push((0..=m).map(|k| point(i as f32 / n as f32 * 2.0 - 1.0, k as f32 / m as f32, side)).collect::<Vec<_>>());
        }
        crate::sculpt::sheet(&rows, Vec3::Y * side)
    };
    let mut frame = Vec::new();
    let spar = |p: Vec<Vec3>, r: f32| sweep(&p.into_iter().map(|p| (p, r, r)).collect::<Vec<_>>(), Vec3::Y, 8, 2.0);
    frame.push(spar((0..=16).map(|i| edge(i as f32 / 8.0 - 1.0).0).collect(), 0.015));
    for r in -(RIBS as i32)..=RIBS as i32 {
        let s = r as f32 / RIBS as f32 * 0.995;
        frame.push(spar((0..=6).map(|k| point(s, k as f32 / 6.0, 0.0) + Vec3::Y * 0.004).collect(), if r == 0 { 0.013 } else { 0.0075 }));
    }
    // A cross tube below, and the king post.
    frame.push(spar(vec![Vec3::new(-0.85, 0.02, 0.02), Vec3::new(0.0, -0.05, -0.02), Vec3::new(0.85, 0.02, 0.02)], 0.011));
    (joined([skin(1.0), skin(-1.0)]), joined(frame))
}

/// How far a wing is open, this long after it was let go: out with a snap, a little
/// beyond, and back.
pub fn unfold(t: f32) -> Vec3 {
    let k = (t / 0.22).clamp(0.0, 1.0);
    let over = (t * 26.0).sin() * (-t * 11.0).exp() * 0.10;
    let open = k * k * (3.0 - 2.0 * k);
    Vec3::new(0.12 + 0.88 * open + over, 1.0 + over * 0.5, 0.70 + 0.30 * open)
}

/// A blade with an edge on either side, drawn to a point: the light, and its core.
pub fn blade() -> (Mesh, Mesh) {
    let run = |w: f32, t: f32, tip: f32| sweep(&[(Vec3::Y * 0.085, w * 0.72, t), (Vec3::Y * 0.12, w, t), (Vec3::Y * 0.60, w * 0.92, t), (Vec3::Y * (tip - 0.10), w * 0.70, t * 0.9), (Vec3::Y * tip, w * 0.06, t * 0.2)], Vec3::X, 12, 1.25);
    (run(0.026, 0.0065, 0.90), run(0.0085, 0.0040, 0.84))
}

/// From arm space to the runner's forearm, which hangs the other way up.
pub fn on_runner(p: &Piece) -> Transform {
    let flip = Transform { translation: Vec3::new(0.0, -0.075, 0.0), rotation: Quat::from_rotation_z(std::f32::consts::PI), scale: Vec3::splat(0.98) };
    flip * p.tf
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_glove_and_tool_looks_like_nothing_else() {
        let print = |v: Vec<Piece>| format!("{:?}", v.iter().map(|p| (p.form, p.paint, p.tf.translation, p.tf.scale)).collect::<Vec<_>>());
        let look = |g: Glove| {
            let f = finish(&Loadout { glove: g, ..default() });
            format!("{}{}{:?}{:?}{}{}", print(glove(g, 60)), print(right_tool(g)), f.base, f.trim, f.rough, f.metal)
        };
        let all: Vec<String> = Glove::ALL.iter().map(|g| look(*g)).collect();
        for (i, a) in all.iter().enumerate() {
            for (j, b) in all.iter().enumerate().skip(i + 1) {
                assert!(a != b, "{:?} and {:?} are the same thing", Glove::ALL[i], Glove::ALL[j]);
            }
        }
        for g in LeftGear::ALL.iter().skip(1) {
            assert!(left_tool(*g).len() > 6, "{g:?}");
        }
        // Lights that tell something are on the tools that have something to tell.
        let has = |g: LeftGear, p: Paint| left_tool(g).iter().any(|x| x.paint == p);
        assert!(has(LeftGear::Grappler, Paint::Pip(0)) && has(LeftGear::Grappler, Paint::Lock));
        assert!(has(LeftGear::Pulse, Paint::Pip(1)) && has(LeftGear::IceAxe, Paint::Pip(2)) && has(LeftGear::Redirector, Paint::Pip(0)) && has(LeftGear::MagRail, Paint::Coil(4)));
    }

    #[test]
    fn a_wing_unfolds_and_stays_open() {
        assert!(unfold(0.0).x < 0.2 && unfold(0.12).x < 0.9);
        assert!((0..400).map(|k| 0.4 + k as f32 * 0.01).all(|t| unfold(t).distance(Vec3::ONE) < 0.02));
        let (cloth, frame) = canopy();
        assert!(cloth.count_vertices() < 2000 && frame.count_vertices() < 4000);
    }

    #[test]
    fn rods_are_whole() {
        let m = rod();
        let p: Vec<Vec3> = m.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap().iter().map(|p| Vec3::from(*p)).collect();
        let i: Vec<usize> = m.indices().unwrap().iter().collect();
        let v: f32 = i.chunks(3).map(|t| p[t[0]].dot(p[t[1]].cross(p[t[2]])) / 6.0).sum();
        assert!((v - 0.76).abs() < 0.03, "{v}");
    }

    #[test]
    fn hands_have_their_thumbs_on_the_inside() {
        let reach = |m: &Mesh| {
            let p = m.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap();
            (p.iter().map(|p| p[0]).fold(f32::MAX, f32::min), p.iter().map(|p| p[0]).fold(f32::MIN, f32::max), p.iter().map(|p| p[1]).fold(f32::MIN, f32::max))
        };
        let (right, left) = (reach(&hand(1.0).digits), reach(&hand(-1.0).digits));
        assert!(right.0 < -0.055 && right.1 < 0.050 && left.1 > 0.055 && left.0 > -0.050, "{right:?} {left:?}");
        // Knuckles where the plates of the gloves expect them, and no giant.
        assert!((0.255..0.290).contains(&right.2), "{}", right.2);
        for h in [hand(1.0), hand(-1.0)] {
            assert!(h.digits.count_vertices() + h.palm.count_vertices() + h.guards.count_vertices() + h.pads.count_vertices() < 14_000);
        }
    }

    #[test]
    fn the_adaptive_glove_changes_as_it_grows() {
        let ranks: Vec<usize> = (1..=MAX_LEVEL).map(|l| rank(Glove::Adaptive, l)).collect();
        assert!(ranks.windows(2).all(|w| w[1] >= w[0]) && ranks[0] == 1 && *ranks.last().unwrap() == 13);
        assert!(glove(Glove::Adaptive, 60).len() > glove(Glove::Adaptive, 1).len() + 15);
    }
}
