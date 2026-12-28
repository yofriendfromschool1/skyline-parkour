//! The runner on a turntable, without the game: builds the meshes, poses, lights and draws
//! them on the processor. For judging shapes quickly while working on them.
//!
//! `cargo run --release -p client --example figure -- out.ppm [pose] [view...]`
#![allow(dead_code)]

#[path = "../src/bones.rs"]
mod bones;
#[path = "../src/flesh.rs"]
mod flesh;
#[path = "../src/pose.rs"]
mod pose;

use bones::Pose;
use flesh::{PARTS, Part, Person};
use pose::{RigInput, target};
use shared::glam::{Mat4, Quat, Vec3};
use shared::movement::{MoveState, VaultMode};
use std::time::Instant;

/// Where a view stands: turn, height of the eye, what it looks at, how far off, how wide.
struct View {
    turn: f32,
    high: f32,
    at: Vec3,
    far: f32,
    fov: f32,
}

fn view(name: &str) -> View {
    let v = |turn: f32, high: f32, y: f32, far: f32, fov: f32| View { turn: turn.to_radians(), high, at: Vec3::Y * y, far, fov };
    match name {
        "front" => v(0.0, 1.25, 0.93, 4.6, 0.44),
        "quarter" => v(35.0, 1.35, 0.93, 4.6, 0.44),
        "side" => v(90.0, 1.25, 0.93, 4.6, 0.44),
        "back" => v(180.0, 1.3, 0.93, 4.6, 0.44),
        "backq" => v(215.0, 1.4, 0.93, 4.6, 0.44),
        "face" => v(0.0, 1.70, 1.64, 1.5, 0.30),
        "faceq" => v(38.0, 1.72, 1.64, 1.5, 0.30),
        "faces" => v(90.0, 1.70, 1.64, 1.5, 0.30),
        "faceb" => v(150.0, 1.80, 1.62, 1.5, 0.32),
        "chest" => v(20.0, 1.45, 1.28, 2.2, 0.34),
        "legs" => v(28.0, 0.75, 0.45, 2.4, 0.40),
        "legsb" => v(205.0, 0.75, 0.45, 2.4, 0.40),
        "shoe" => View { turn: 55f32.to_radians(), high: 0.45, at: Vec3::new(0.11, 0.05, -0.06), far: 1.0, fov: 0.36 },
        "handf" => View { turn: 75f32.to_radians(), high: 0.95, at: Vec3::new(0.24, 0.80, 0.0), far: 0.9, fov: 0.36 },
        "handb" => View { turn: -20f32.to_radians(), high: 0.95, at: Vec3::new(0.24, 0.80, 0.0), far: 0.9, fov: 0.36 },
        n => v(n.parse().unwrap_or(0.0), 1.3, 0.93, 4.6, 0.44),
    }
}

/// A pose by the name of its state, with a phase or a time after a colon, in turns or
/// seconds: `run:0.3`.
fn posed(name: &str) -> (Pose, f32) {
    let (name, at) = name.split_once(':').map_or((name, 0.0), |(n, a)| (n, a.parse().unwrap_or(0.0)));
    let v = Vec3::new;
    let go = |state: MoveState, vel: Vec3, since: f32| RigInput { state, vel, since, ..Default::default() };
    use MoveState::*;
    let d = match name {
        "rest" => {
            let mut p = Pose::default();
            for b in bones::ALL.into_iter().take(bones::POSED) {
                p.turn[b as usize] = b.at_rest();
            }
            return (p, 0.0);
        }
        "run" => go(Run, v(0.0, 0.0, -10.7), 0.0),
        "jog" => go(Run, v(0.0, 0.0, -4.0), 0.0),
        "rush" => go(Run, v(0.0, 0.0, -20.0), 0.0),
        "crouch" => go(Crouch, Vec3::ZERO, at),
        "wallrun" => go(WallrunL, v(0.0, 0.0, -11.0), 0.0),
        "climb" => go(WallClimb, v(0.0, 6.0, 0.0), 0.0),
        "dive" => go(Dive, v(0.0, -18.0, -12.0), 0.4 + at),
        "slide" => go(Slide, v(0.0, 0.0, -14.0), at),
        "roll" => go(Roll, v(0.0, 0.0, -10.0), at),
        "coil" => go(Coil, v(0.0, 2.0, -9.0), at),
        "rise" => go(Air, v(0.0, 6.0, -9.0), at),
        "fall" => go(Air, v(0.0, -10.0, -9.0), at),
        "drop" => go(Dropdown, v(0.0, -4.0, 0.0), at),
        "monkey" => RigInput { vault: Some((VaultMode::Monkey, at)), ..go(Vault, v(0.0, 0.0, -10.0), at) },
        "speed" => RigInput { vault: Some((VaultMode::Speed, at)), ..go(Vault, v(0.0, 0.0, -14.0), at) },
        "spin" => RigInput { spin: at * std::f32::consts::TAU, ..go(Air, v(0.0, 5.0, -8.0), 0.1) },
        "mantle" => go(Mantle, Vec3::ZERO, at),
        "zip" => go(Zipline, v(0.0, 0.0, -14.0), at),
        "winch" => go(Swing, v(0.0, 0.0, -14.0), at),
        "glide" => go(Glide, v(0.0, -2.0, -14.0), at),
        "suit" => go(Wingsuit, v(0.0, -6.0, -24.0), at),
        "sky" => go(Skydive, v(0.0, -40.0, -6.0), at),
        "skate" => go(Skate, v(0.0, 0.0, -14.0), at),
        "hang" => go(MagHang, Vec3::ZERO, at),
        "axe" => go(AxeHang, Vec3::ZERO, at),
        "boost" => go(Boost, v(0.0, 12.0, 0.0), at),
        "down" => go(Downshift, v(0.0, -24.0, -8.0), at),
        "hurt" => go(Stagger, Vec3::ZERO, at),
        _ => go(Idle, Vec3::ZERO, at),
    };
    let mut p = target(&d, at * std::f32::consts::TAU, 0.0);
    if name == "roll" {
        p.turn[0] = Quat::from_rotation_x(-pose::tumble(at));
    }
    (p, d.spin)
}

/// Where every knot goes in a pose, and which way it faces.
fn bent(s: &flesh::Skin, skinning: &[Mat4]) -> (Vec<Vec3>, Vec<Vec3>) {
    (0..s.pos.len())
        .map(|i| {
            let m = (0..4).fold(Mat4::ZERO, |m, k| m + skinning[s.bones[i][k] as usize] * s.weights[i][k]);
            (m.transform_point3(s.pos[i]), m.transform_vector3(s.nor[i]).normalize_or(Vec3::Y))
        })
        .unzip()
}

struct Shape {
    pos: Vec<Vec3>,
    nor: Vec<Vec3>,
    color: Vec<Vec3>,
    idx: Vec<u32>,
    shine: f32,
}

/// Depth of the nearest thing along one direction, for shadows.
struct Shade {
    to: Mat4,
    depth: Vec<f32>,
}
const SHADE: usize = 1400;

fn shade(shapes: &[Shape], sun: Vec3) -> Shade {
    let to = shared::glam::camera::rh::proj::directx::orthographic(-1.2, 1.2, -1.2, 1.2, 0.0, 6.0) * shared::glam::camera::rh::view::look_at_mat4(Vec3::Y * 0.9 + sun * 3.0, Vec3::Y * 0.9, Vec3::Y);
    let mut depth = vec![f32::MAX; SHADE * SHADE];
    for s in shapes {
        for t in s.idx.chunks(3) {
            let p = [0, 1, 2].map(|k| {
                let q = to.transform_point3(s.pos[t[k] as usize]);
                Vec3::new((q.x * 0.5 + 0.5) * SHADE as f32, (0.5 - q.y * 0.5) * SHADE as f32, q.z)
            });
            fill(p, SHADE, SHADE, |i, w| {
                let z = p[0].z * w[0] + p[1].z * w[1] + p[2].z * w[2];
                if z < depth[i] {
                    depth[i] = z;
                }
            });
        }
    }
    Shade { to, depth }
}

impl Shade {
    fn lit(&self, p: Vec3, n: Vec3) -> f32 {
        let q = self.to.transform_point3(p + n * 0.006);
        let (x, y) = ((q.x * 0.5 + 0.5) * SHADE as f32, (0.5 - q.y * 0.5) * SHADE as f32);
        let mut sum = 0.0;
        for (a, b) in [(-1.4, -0.6), (0.6, -1.4), (1.4, 0.6), (-0.6, 1.4), (0.0, 0.0)] {
            let (i, j) = ((x + a) as isize, (y + b) as isize);
            if i < 0 || j < 0 || i >= SHADE as isize || j >= SHADE as isize || self.depth[j as usize * SHADE + i as usize] > q.z - 0.0012 {
                sum += 0.2;
            }
        }
        sum
    }
}

fn fill(p: [Vec3; 3], w: usize, h: usize, mut dot: impl FnMut(usize, [f32; 3])) {
    let (x0, x1) = (p[0].x.min(p[1].x).min(p[2].x).floor().max(0.0), p[0].x.max(p[1].x).max(p[2].x).ceil().min(w as f32 - 1.0));
    let (y0, y1) = (p[0].y.min(p[1].y).min(p[2].y).floor().max(0.0), p[0].y.max(p[1].y).max(p[2].y).ceil().min(h as f32 - 1.0));
    let area = (p[1].x - p[0].x) * (p[2].y - p[0].y) - (p[2].x - p[0].x) * (p[1].y - p[0].y);
    if area.abs() < 1e-9 || x1 < x0 || y1 < y0 {
        return;
    }
    for y in y0 as usize..=y1 as usize {
        for x in x0 as usize..=x1 as usize {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let a = ((p[1].x - px) * (p[2].y - py) - (p[2].x - px) * (p[1].y - py)) / area;
            let b = ((p[2].x - px) * (p[0].y - py) - (p[0].x - px) * (p[2].y - py)) / area;
            let c = 1.0 - a - b;
            if a >= -1e-4 && b >= -1e-4 && c >= -1e-4 {
                dot(y * w + x, [a, b, c]);
            }
        }
    }
}

fn draw(shapes: &[Shape], v: &View, w: usize, h: usize, warm: bool) -> Vec<Vec3> {
    let (w2, h2) = (w * 2, h * 2);
    // The runner looks toward -Z, and a view of 0 looks them in the face.
    let eye = v.at + Vec3::new(v.turn.sin() * v.far, v.high - v.at.y, -v.turn.cos() * v.far);
    let cam = shared::glam::camera::rh::proj::directx::perspective(v.fov, w as f32 / h as f32, 0.05, 20.0) * shared::glam::camera::rh::view::look_at_mat4(eye, v.at, Vec3::Y);
    // Light comes over the viewer's left shoulder.
    let a = v.turn - 0.75;
    let sun = Vec3::new(a.sin() * 0.72, 0.62, -a.cos() * 0.72).normalize();
    let dark = shade(shapes, sun);
    let back = Vec3::new(-(v.turn + 0.6).sin(), 0.45, (v.turn + 0.6).cos()).normalize();
    let mut depth = vec![f32::MAX; w2 * h2];
    let mut img = vec![Vec3::ZERO; w2 * h2];
    for (i, c) in img.iter_mut().enumerate() {
        let y = (i / w2) as f32 / h2 as f32;
        *c = Vec3::new(0.36, 0.39, 0.43).lerp(Vec3::new(0.16, 0.17, 0.19), y);
    }
    let (sunny, sky, ground) = if warm { (Vec3::new(3.4, 2.1, 1.2), Vec3::new(0.34, 0.36, 0.55), Vec3::new(0.22, 0.14, 0.12)) } else { (Vec3::new(2.7, 2.6, 2.4), Vec3::new(0.52, 0.60, 0.74), Vec3::new(0.24, 0.23, 0.21)) };
    for s in shapes {
        for t in s.idx.chunks(3) {
            let k = [t[0], t[1], t[2]].map(|i| i as usize);
            let q = k.map(|i| cam * s.pos[i].extend(1.0));
            if q.iter().any(|q| q.w < 0.05) {
                continue;
            }
            let p = q.map(|q| Vec3::new((q.x / q.w * 0.5 + 0.5) * w2 as f32, (0.5 - q.y / q.w * 0.5) * h2 as f32, q.z / q.w));
            let area = (p[1].x - p[0].x) * (p[2].y - p[0].y) - (p[2].x - p[0].x) * (p[1].y - p[0].y);
            if area > 0.0 {
                // Turned away.
                continue;
            }
            fill(p, w2, h2, |i, b| {
                let z = p[0].z * b[0] + p[1].z * b[1] + p[2].z * b[2];
                if z >= depth[i] {
                    return;
                }
                depth[i] = z;
                let mix = |v: [Vec3; 3]| v[0] * b[0] + v[1] * b[1] + v[2] * b[2];
                let (n, at, c) = (mix(k.map(|i| s.nor[i])).normalize_or(Vec3::Y), mix(k.map(|i| s.pos[i])), mix(k.map(|i| s.color[i])));
                let to = (eye - at).normalize();
                let lit = n.dot(sun).max(0.0) * dark.lit(at, n);
                let amb = ground.lerp(sky, n.y * 0.5 + 0.5);
                let rim = n.dot(back).max(0.0).powi(2) * (1.0 - n.dot(to).max(0.0)).powi(2) * 1.3;
                let half = (sun + to).normalize();
                let gloss = n.dot(half).max(0.0).powf(8.0 + s.shine * 180.0) * s.shine * 1.6 * dark.lit(at, n);
                let mirror = (1.0 - n.dot(to).max(0.0)).powi(5) * 0.35 * s.shine + s.shine * 0.10 * step(n, to);
                img[i] = c * (sunny * lit * 0.62 + amb * 0.95 + sky * rim) + sunny * gloss * 0.5 + sky * mirror;
            });
        }
    }
    (0..w * h)
        .map(|i| {
            let (x, y) = (i % w * 2, i / w * 2);
            let c = (img[y * w2 + x] + img[y * w2 + x + 1] + img[(y + 1) * w2 + x] + img[(y + 1) * w2 + x + 1]) * 0.25;
            c / (Vec3::ONE + c * 0.42)
        })
        .collect()
}

fn step(n: Vec3, to: Vec3) -> f32 {
    let r = 2.0 * n.dot(to) * n - to;
    (r.y * 3.0).clamp(0.0, 1.0)
}

/// What a part is painted in, and how it shines.
pub fn paint(p: Part) -> (Vec3, f32) {
    let v = Vec3::new;
    match p {
        Part::Thread => (Vec3::ONE, 0.30),
        Part::Jacket | Part::Vest => (v(0.42, 0.405, 0.375), 0.04),
        Part::Zip => (v(0.035, 0.037, 0.042), 0.35),
        Part::Cords => (v(0.36, 0.20, 0.13), 0.10),
        Part::Hair => (v(0.022, 0.017, 0.014), 0.25),
        Part::Trousers => (v(0.050, 0.055, 0.066), 0.05),
        Part::Face | Part::Hand => (v(0.42, 0.25, 0.17), 0.16),
        Part::Gaiter => (v(0.030, 0.033, 0.040), 0.05),
        Part::Lens => (v(0.012, 0.013, 0.016), 0.95),
        Part::Frame => (v(0.020, 0.021, 0.024), 0.30),
        Part::Sling => (v(0.040, 0.043, 0.050), 0.10),
        Part::Pouch => (v(0.060, 0.066, 0.078), 0.08),
        Part::Straps => (v(0.040, 0.043, 0.050), 0.08),
        Part::Sleeve => (v(0.42, 0.405, 0.375), 0.04),
        Part::Upper => (v(0.50, 0.49, 0.46), 0.08),
        Part::Midsole => (v(0.72, 0.70, 0.66), 0.10),
        Part::Outsole => (v(0.055, 0.056, 0.060), 0.12),
        Part::Laces => (v(0.62, 0.60, 0.56), 0.06),
        Part::Sock => (v(0.050, 0.052, 0.058), 0.03),
        Part::HalfGlove | Part::Glove => (v(0.045, 0.048, 0.055), 0.12),
        Part::Strap | Part::Guard | Part::Grip | Part::Buckle => (v(0.022, 0.023, 0.026), 0.22),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let out = args.first().cloned().unwrap_or_else(|| "figure.ppm".into());
    let name = args.get(1).cloned().unwrap_or_else(|| "stand".into());
    let views: Vec<&str> = if args.len() > 2 { args[2..].iter().map(|s| s.as_str()).collect() } else { vec!["front", "quarter", "side", "back"] };
    let coarse = std::env::var("COARSE").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0);
    let whole = std::env::var("GLOVE").is_ok();
    let pack = std::env::var("PACK").is_ok();
    let t = Instant::now();
    let who = Person::new(coarse);
    let worn: Vec<(Part, flesh::Skin)> = PARTS.into_iter().filter(|p| !matches!(p, Part::Vest | Part::Sleeve) && (if pack { !matches!(p, Part::Sling | Part::Pouch) } else { *p != Part::Straps }) && if whole { *p != Part::HalfGlove && *p != Part::Hand } else { *p != Part::Glove && *p != Part::Guard }).map(|p| (p, p.worn(&p.make(&who, coarse)))).collect();
    let knots: usize = worn.iter().map(|w| w.1.pos.len()).sum();
    let tris: usize = worn.iter().map(|w| w.1.idx.len() / 3).sum();
    eprintln!("made in {:.0} ms: {knots} knots, {tris} triangles", t.elapsed().as_secs_f32() * 1000.0);
    if std::env::var("SIZES").is_ok() {
        for (p, w) in &worn {
            eprintln!("  {p:?}: {} knots", w.pos.len());
        }
    }
    let rest = bones::rest();
    // Several poses side by side when they are given with commas, each seen from every view.
    let pose_names: Vec<&str> = name.split(',').collect();
    let (w, h) = std::env::var("SIZE").ok().and_then(|s| s.split_once('x').map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap()))).unwrap_or((460usize, 900usize));
    let warm = std::env::var("SUNSET").is_ok();
    let floor = std::env::var("NOFLOOR").is_err();
    let mut pics: Vec<Vec<Vec3>> = Vec::new();
    for name in &pose_names {
    let (pose, spin) = posed(name);
    let turn = Mat4::from_rotation_y(spin);
    let skinning: Vec<Mat4> = pose.globals().iter().zip(&rest).map(|(g, r)| turn * *g * r.inverse()).collect();
    let mut shapes: Vec<Shape> = worn
        .iter()
        .map(|(p, s)| {
            let (pos, nor) = bent(s, &skinning);
            let (c, shine) = paint(*p);
            Shape { pos, nor, color: s.color.iter().map(|k| c * Vec3::new(k[0], k[1], k[2])).collect(), idx: s.idx.clone(), shine }
        })
        .collect();
    if floor {
        // Something to stand on.
        let g = 3.0;
        shapes.push(Shape { pos: vec![Vec3::new(-g, 0.0, -g), Vec3::new(g, 0.0, -g), Vec3::new(g, 0.0, g), Vec3::new(-g, 0.0, g)], nor: vec![Vec3::Y; 4], color: vec![Vec3::splat(0.22); 4], idx: vec![0, 2, 1, 0, 3, 2], shine: 0.0 });
    }
    let more: Vec<Vec<Vec3>> = std::thread::scope(|s| {
        let shapes = &shapes;
        views.iter().map(|n| s.spawn(move || draw(shapes, &view(n), w, h, warm))).collect::<Vec<_>>().into_iter().map(|h| h.join().unwrap()).collect()
    });
    pics.extend(more);
    }
    let mut data = format!("P6\n{} {h}\n255\n", w * pics.len()).into_bytes();
    for y in 0..h {
        for p in &pics {
            for x in 0..w {
                let c = p[y * w + x];
                data.extend([c.x, c.y, c.z].map(|v| (v.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8));
            }
        }
    }
    std::fs::write(&out, data).unwrap();
}
