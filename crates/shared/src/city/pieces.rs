//! Climbing set pieces, built in the local frame of a building face.

use super::r#gen::Gen;
use crate::bot::{Leg, Waypoint};
use crate::movement::Tuning;
use crate::world::{LandingMat, Pad, Role, Solid, Surface};
use glam::{Vec2, Vec3};

/// Local frame on a wall: `s` runs along it, `d` points out of it.
#[derive(Clone, Copy, Debug)]
pub struct Face {
    pub o: Vec2,
    pub n: Vec2,
    pub t: Vec2,
    /// Half the wall's length.
    pub half: f32,
}

impl Face {
    /// Side 0..4 = +X, +Z, -X, -Z of a rectangle.
    pub fn of(center: Vec2, half: Vec2, side: usize) -> Self {
        let n = [Vec2::X, Vec2::Y, Vec2::NEG_X, Vec2::NEG_Y][side % 4];
        Self { o: center + n * half, n, t: Vec2::new(-n.y, n.x), half: if side.is_multiple_of(2) { half.y } else { half.x } }
    }

    /// Same wall, running the other way.
    pub fn flip(self) -> Self {
        Self { t: -self.t, ..self }
    }

    pub fn at(&self, s: f32, d: f32, y: f32) -> Vec3 {
        let p = self.o + self.t * s + self.n * d;
        Vec3::new(p.x, y, p.y)
    }

    /// Axis-aligned block from ranges of s, d and y.
    pub fn block(&self, s: [f32; 2], d: [f32; 2], y: [f32; 2], surface: Surface, role: Role) -> Solid {
        let (a, b) = (self.at(s[0], d[0], y[0]), self.at(s[1], d[1], y[1]));
        Solid::from_min_max(a.min(b), a.max(b), surface, role)
    }

    /// Which side the wall is on when running toward +s: +1 right, -1 left.
    pub fn wall_side(&self) -> f32 {
        let right = Vec2::new(-self.t.y, self.t.x);
        right.dot(-self.n).signum()
    }
}

/// Velocity that carries a runner from `from` to `to`, peaking `clear` above
/// the higher of the two.
pub fn launch(from: Vec3, to: Vec3, clear: f32) -> Vec3 {
    let t = Tuning::default();
    let dh = to.y - from.y;
    let apex = dh.max(0.0) + clear;
    let vy = (2.0 * t.gravity_up * apex).sqrt();
    let time = vy / t.gravity_up + (2.0 * (apex - dh) / t.gravity_down).sqrt();
    let flat = Vec3::new(to.x - from.x, 0.0, to.z - from.z);
    flat / time + Vec3::Y * vy
}

/// Points along a launch, for clearance checks and previews.
pub fn launch_arc(from: Vec3, v: Vec3, to_y: f32) -> Vec<Vec3> {
    let t = Tuning::default();
    let (mut p, mut v, dt) = (from, v, 1.0 / 40.0);
    let mut out = vec![p];
    while (v.y > 0.0 || p.y > to_y) && out.len() < 400 {
        let g = if v.y > 0.0 { t.gravity_up } else { t.gravity_down };
        p += v * dt - Vec3::Y * 0.5 * g * dt * dt;
        v.y -= g * dt;
        out.push(p);
    }
    out
}

/// Tallest single step in a scaffold: a standing jump plus a ledge grab.
const STEP_UP: f32 = 3.2;
pub const BALCONY: f32 = 4.0;
/// Highest shaft two climb boosts and a climb out are asked to do.
const SHAFT: f32 = 13.4;
/// Depth of the step halfway up a tall shaft.
const STEP_BACK: f32 = 1.1;
/// Where a shaft's hanging fin begins, and its thickness. What is left to the
/// pillar is as far as a boost can be steered across before it tops out.
const FIN: f32 = 2.0;
const FIN_THICK: f32 = 0.6;

#[derive(Clone, Copy, Debug)]
pub enum Piece {
    /// Zig-zag platforms.
    Scaffold,
    /// Double wall-climb shaft.
    Chimney,
    /// Run along the facade to the next balcony, same height.
    Wallrun,
    Pad,
    /// Continue the other way along the wall.
    Turn,
}

impl Gen {
    fn accent(&self, y: f32) -> Surface {
        [Surface::RunnerRed, Surface::RunnerOrange, Surface::RunnerCyan][(y as usize / 9) % 3]
    }

    /// Zig-zag platforms from `y` to `y + rise`, starting at `s` and working
    /// toward +s. With `exit_len` a balcony is added on top, otherwise the last
    /// step goes onto the roof behind the wall.
    pub fn scaffold(&mut self, f: Face, s: f32, y: f32, rise: f32, exit_len: f32, depth: f32) -> (f32, Vec<Waypoint>) {
        let mut steps = (rise / STEP_UP).ceil().max(1.0) as usize;
        if exit_len > 0.0 && steps % 2 == 1 {
            steps += 1;
        }
        let h = rise / steps as f32;
        let lane = depth * 0.5;
        let mut path = vec![Waypoint::new(f.at(s, lane, y), Leg::Run)];
        let red = self.accent(y);
        for k in 0..steps - 1 {
            let s0 = if k % 2 == 0 { s + 2.2 } else { s + 5.6 };
            let top = y + h * (k + 1) as f32;
            self.solids.push(f.block([s0, s0 + 3.2], [0.0, depth], [top - 0.25, top], Surface::Metal, Role::Route));
            // Bright lip on the grab edge.
            self.solids.push(f.block([s0 - 0.02, s0 + 3.22], [depth - 0.12, depth + 0.02], [top - 0.27, top + 0.015], red, Role::Decor));
            path.push(Waypoint::new(f.at(s0 + 1.6, lane, top), Leg::Ledge));
        }
        let top = y + rise;
        // Hoist cables make it read as a window-washer rig.
        for ds in [2.3, 5.5, 8.7] {
            self.solids.push(f.block([s + ds - 0.03, s + ds + 0.03], [depth - 0.08, depth - 0.02], [y + h - 0.2, top + 1.2], Surface::Metal, Role::Decor));
        }
        // Netting outside of it, higher up, on poles.
        if rise > 6.0 && (f.o.x * 3.7 + f.o.y * 1.9 + y).rem_euclid(1.0) < 0.55 {
            let (low, high) = (y + rise * 0.38, top + 0.9);
            let d = depth + 0.14;
            for ds in [2.1, 5.5, 8.9] {
                self.solids.push(f.block([s + ds - 0.03, s + ds + 0.03], [d - 0.03, d + 0.03], [y, high + 0.1], Surface::Metal, Role::Decor));
            }
            for h in [low, (low + high) * 0.5, high] {
                self.solids.push(f.block([s + 2.0, s + 9.0], [d - 0.022, d + 0.022], [h - 0.022, h + 0.022], Surface::Metal, Role::Decor));
            }
            self.solids.push(f.block([s + 2.1, s + 8.9], [d + 0.026, d + 0.040], [low, high], Surface::Net, Role::Decor));
        }
        if exit_len > 0.0 {
            self.balcony(f, s + 5.6, exit_len, top, BALCONY);
            path.push(Waypoint::new(f.at(s + 5.6 + 1.5, lane, top), Leg::Ledge));
            (s + 5.6 + 1.5, path)
        } else {
            let last = if steps < 2 { s + 2.2 } else if (steps - 2).is_multiple_of(2) { s + 3.8 } else { s + 7.2 };
            path.push(Waypoint::new(f.at(last, -1.3, top), Leg::Ledge));
            (last, path)
        }
    }

    pub fn balcony(&mut self, f: Face, s: f32, len: f32, y: f32, depth: f32) {
        self.solids.push(f.block([s, s + len], [0.0, depth], [y - 0.4, y], Surface::White, Role::Route));
        let red = self.accent(y);
        self.solids.push(f.block([s - 0.03, s + len + 0.03], [depth - 0.15, depth + 0.03], [y - 0.42, y + 0.02], red, Role::Decor));
        for ds in [0.6, len - 0.6] {
            self.solids.push(f.block([s + ds - 0.12, s + ds + 0.12], [0.0, depth * 0.7], [y - 1.0, y - 0.4], Surface::Metal, Role::Decor));
        }
    }

    /// Shaft between a hanging fin and a solid pillar whose top is the exit. Two
    /// climb boosts only go so high, so tall shafts get a step to stand on halfway.
    pub fn chimney(&mut self, f: Face, s: f32, y: f32, rise: f32, exit_len: f32, floor: bool) -> (f32, Vec<Waypoint>) {
        if floor {
            self.solids.push(f.block([s - 1.0, s + 5.9], [0.0, BALCONY], [y - 0.4, y], Surface::White, Role::Route));
        }
        let red = self.accent(y);
        let lane = 1.75;
        let mut path = vec![Waypoint::new(f.at(s, lane, y), Leg::Run)];
        let stages = if rise > SHAFT { 2 } else { 1 };
        let h = rise / stages as f32;
        let head = y + rise + 1.6;
        self.solids.push(f.block([s + FIN, s + FIN + FIN_THICK], [0.0, 3.5], [y + 2.4, head], Surface::Concrete, Role::Route));
        for k in 0..stages {
            let (y0, y1) = (y + h * k as f32, y + h * (k + 1) as f32);
            let last = k + 1 == stages;
            // The lower half stands closer in, which leaves the step on top of it.
            let pillar = s + 5.9 - if last { 0.0 } else { STEP_BACK };
            self.solids.push(f.block([pillar, s + 5.9 + exit_len], [0.0, BALCONY], [if k == 0 { y - 0.4 } else { y0 }, y1], Surface::Concrete, Role::Route));
            for d in [1.0, 2.5] {
                self.solids.push(f.block([pillar - 0.03, pillar + 0.01], [d - 0.12, d + 0.12], [y0 + 0.4, y1 - 0.1], red, Role::Decor));
            }
            path.push(Waypoint::new(f.at(pillar + if last { 1.5 } else { 0.7 }, lane, y1), Leg::Chimney));
        }
        // Climb stripes on both working faces.
        for d in [1.0, 2.5] {
            let face = s + FIN + FIN_THICK;
            self.solids.push(f.block([face - 0.01, face + 0.03], [d - 0.12, d + 0.12], [y + 2.6, head - 0.2], red, Role::Decor));
        }
        (s + 7.4, path)
    }

    /// Facade wallrun to a balcony at the same height.
    pub fn facade_run(&mut self, f: Face, s: f32, y: f32, len: f32, exit_len: f32) -> (f32, Vec<Waypoint>) {
        let edge = s + 4.5;
        self.balcony(f, edge + len, exit_len, y, BALCONY);
        // Painted run line.
        let red = self.accent(y);
        self.solids.push(f.block([edge + 0.4, edge + len - 0.4], [0.0, 0.03], [y + 0.9, y + 1.15], red, Role::Decor));
        let path = vec![
            Waypoint::new(f.at(s, 0.85, y), Leg::Run),
            Waypoint::new(f.at(edge + len + 2.2, 1.6, y), Leg::Wallrun(f.wall_side())),
        ];
        (edge + len + 2.2, path)
    }

    pub fn pad_piece(&mut self, f: Face, s: f32, y: f32, rise: f32, exit_len: f32) -> (f32, Vec<Waypoint>) {
        let from = f.at(s + 1.6, 2.0, y);
        let to = f.at(s + 5.6 + 2.3, 2.0, y + rise);
        self.balcony(f, s + 5.6, exit_len, y + rise, BALCONY);
        self.pad(from, to, 2.8);
        let path = vec![
            Waypoint::new(f.at(s - 0.6, 2.0, y), Leg::Run),
            Waypoint::new(from, Leg::Pad),
            Waypoint::new(to, Leg::Land),
        ];
        (s + 5.6 + 2.3, path)
    }

    /// Place a launch pad on a surface at `from`, aimed at `to`.
    pub fn pad(&mut self, from: Vec3, to: Vec3, clear: f32) -> Vec3 {
        let r = 1.05;
        let top = from + Vec3::Y * 0.12;
        self.solids.push(Solid::cylinder(from + Vec3::Y * 0.05, r + 0.15, 0.05, Surface::Metal, Role::Route));
        self.solids.push(Solid::cylinder(from + Vec3::Y * 0.06, r, 0.06, Surface::NeonCyan, Role::Route));
        let v = launch(top, to, clear);
        self.pads.push(Pad { pos: top, radius: r, launch: v });
        v
    }

    pub fn mat(&mut self, at: Vec3, half: Vec2) {
        let h = 0.35;
        self.solids.push(Solid::block(
            at + Vec3::Y * h * 0.5,
            Vec3::new(half.x, h * 0.5, half.y),
            Surface::MatRed,
            Role::Route,
        ));
        for sx in [-1.0, 1.0] {
            self.solids.push(Solid::block(
                at + Vec3::new(sx * half.x * 0.82, h + 0.004, 0.0),
                Vec3::new(half.x * 0.08, 0.006, half.y * 0.98),
                Surface::White,
                Role::Decor,
            ));
        }
        self.mats.push(LandingMat { pos: at + Vec3::Y * h, half });
    }

    /// Chain pieces up a wall from a floor at `y0` to the roof at `y1`. The last
    /// balcony ends flush with that roof.
    pub fn face_climb(&mut self, face: Face, s0: f32, y0: f32, y1: f32, seq: &[Piece]) -> Vec<Waypoint> {
        let climbs = seq.iter().filter(|p| matches!(p, Piece::Scaffold | Piece::Chimney | Piece::Pad)).count();
        let rise = (y1 - y0) / climbs as f32;
        let (mut f, mut s, mut y) = (face, s0, y0);
        let mut path = Vec::new();
        for (i, p) in seq.iter().enumerate() {
            // Wallruns need a longer run-up on the balcony before them.
            let exit = match seq.get(i + 1) {
                Some(Piece::Wallrun) => 6.2,
                Some(Piece::Turn) if matches!(seq.get(i + 2), Some(Piece::Pad)) => 5.6,
                Some(Piece::Turn) => 4.6,
                _ => 5.0,
            };
            let floor = i > 0;
            let (next, mut part) = match p {
                Piece::Scaffold => self.scaffold(f, s, y, rise, exit, 1.6),
                Piece::Chimney => self.chimney(f, s, y, rise, exit, floor),
                Piece::Wallrun => self.facade_run(f, s, y, 14.0, exit),
                Piece::Pad => self.pad_piece(f, s, y, rise, exit),
                Piece::Turn => {
                    f = f.flip();
                    // A pad needs its whole disc on the balcony, not over the edge.
                    s = -s - if matches!(seq.get(i + 1), Some(Piece::Pad)) { 2.6 } else { 0.0 };
                    continue;
                }
            };
            if !matches!(p, Piece::Wallrun) {
                y += rise;
            }
            s = next;
            path.append(&mut part);
        }
        path.push(Waypoint::new(f.at(s, -2.0, y1), Leg::Run));
        path
    }
}
