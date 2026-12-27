//! What gloves and arm tools are made of, once for both the arms seen from inside
//! and the runner seen from outside.
//!
//! Arm space: +Y runs from the elbow to the fingertips with the wrist at 0.13 and the
//! knuckles at 0.24, +Z is the back of the hand, metres.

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

/// Which material a part takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paint {
    Base,
    Trim,
    Glow,
    Dark,
    Steel,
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

/// Tools for the left arm that came after the first four.
pub fn left_tool(g: LeftGear) -> Vec<Piece> {
    use Form::*;
    use Paint::*;
    let mut v = Vec::new();
    match g {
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
            v.push(at(Cube, Glow, [0.0, 0.246, 0.0975], [0.012, 0.016, 0.003]));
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
            v.push(at(Cone, Glow, [0.0, 0.150, 0.066], [0.030, 0.090, 0.030]));
            v.push(at(Rod, Steel, [0.0, 0.092, 0.066], [0.036, 0.030, 0.036]));
        }
        _ => {}
    }
    v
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
        for g in [LeftGear::Tether, LeftGear::IceAxe, LeftGear::Redirector] {
            assert!(left_tool(g).len() > 6);
        }
    }

    #[test]
    fn the_adaptive_glove_changes_as_it_grows() {
        let ranks: Vec<usize> = (1..=MAX_LEVEL).map(|l| rank(Glove::Adaptive, l)).collect();
        assert!(ranks.windows(2).all(|w| w[1] >= w[0]) && ranks[0] == 1 && *ranks.last().unwrap() == 13);
        assert!(glove(Glove::Adaptive, 60).len() > glove(Glove::Adaptive, 1).len() + 15);
    }
}
