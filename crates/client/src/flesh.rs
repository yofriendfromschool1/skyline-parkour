//! The runner's body and clothes, as shapes that grow into each other.
//!
//! Everything is a distance field: how far a point is from the surface. Muscles, cloth and
//! folds blend there the way they do on a person, which stacked parts never will. A net is
//! laid over each garment, drawn tight onto the surface, and tied to the skeleton.

use crate::bones::{self, Bone};
use shared::glam::{FloatExt, Mat4, Vec2, Vec3, Vec4};
use std::f32::consts::TAU;

// --- shapes ----------------------------------------------------------------------------

/// The nearer of two, melted together over a width of `k`.
pub fn melt(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

/// What is left of `a` outside of `b`, with an edge rounded over `k`.
fn carve(a: f32, b: f32, k: f32) -> f32 {
    -melt(-a, b, k)
}

/// Where both are.
fn both(a: f32, b: f32, k: f32) -> f32 {
    -melt(-a, -b, k)
}

fn step(lo: f32, hi: f32, v: f32) -> f32 {
    let t = ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// 1 around `at`, gone `wide` away from it.
fn near(v: f32, at: f32, wide: f32) -> f32 {
    1.0 - step(0.0, wide, (v - at).abs())
}

/// A limb: from `a` to `b`, thicker at one end.
fn limb(p: Vec3, a: Vec3, b: Vec3, r1: f32, r2: f32) -> f32 {
    let ba = b - a;
    let l2 = ba.length_squared();
    let rr = r1 - r2;
    let a2 = l2 - rr * rr;
    let il2 = 1.0 / l2;
    let pa = p - a;
    let y = pa.dot(ba);
    let z = y - l2;
    let x2 = (pa * l2 - ba * y).length_squared();
    let (y2, z2) = (y * y * l2, z * z * l2);
    let k = rr.signum() * rr * rr * x2;
    if z.signum() * a2 * z2 > k {
        (x2 + z2).sqrt() * il2 - r2
    } else if y.signum() * a2 * y2 < k {
        (x2 + y2).sqrt() * il2 - r1
    } else {
        ((x2 * a2 * il2).sqrt() + y * rr) * il2 - r1
    }
}

fn egg(p: Vec3, c: Vec3, r: Vec3) -> f32 {
    let q = p - c;
    let k0 = (q / r).length();
    let k1 = (q / (r * r)).length();
    if k1 < 1e-6 { -r.min_element() } else { k0 * (k0 - 1.0) / k1 }
}

fn slab(p: Vec3, c: Vec3, half: Vec3, round: f32) -> f32 {
    let q = (p - c).abs() - half + round;
    q.max(Vec3::ZERO).length() + q.max_element().min(0.0) - round
}

/// Oval sections stacked up: height, half width, half depth, and how far back their middle
/// is. `soft` 2 is an ellipse, more is squarer.
struct Stack {
    rows: Vec<Vec4>,
    soft: f32,
}

impl Stack {
    fn new(soft: f32, rows: &[[f32; 4]]) -> Self {
        Self { rows: rows.iter().map(|r| Vec4::from_array(*r)).collect(), soft }
    }

    fn at(&self, y: f32) -> Vec4 {
        let r = &self.rows;
        let n = r.len();
        let i = r.partition_point(|r| r.x < y).clamp(1, n - 1) - 1;
        let get = |i: isize| r[i.clamp(0, n as isize - 1) as usize];
        let (a, b, c, d) = (get(i as isize - 1), get(i as isize), get(i as isize + 1), get(i as isize + 2));
        let t = ((y - b.x) / (c.x - b.x)).clamp(0.0, 1.0);
        // Hermite with slopes that heed uneven spacing.
        let slope = |p: Vec4, q: Vec4, r: Vec4| if r.x > p.x + 1e-5 { (r - p) / (r.x - p.x) } else { (r - q) / (r.x - q.x).max(1e-5) };
        let (m0, m1) = (slope(a, b, c) * (c.x - b.x), slope(b, c, d) * (c.x - b.x));
        let (t2, t3) = (t * t, t * t * t);
        b * (2.0 * t3 - 3.0 * t2 + 1.0) + m0 * (t3 - 2.0 * t2 + t) + c * (-2.0 * t3 + 3.0 * t2) + m1 * (t3 - t2)
    }

    /// Distance, about; the ends are closed and rounded over `k`.
    fn far(&self, p: Vec3, k: f32) -> f32 {
        let (lo, hi) = (self.rows[0].x, self.rows[self.rows.len() - 1].x);
        let s = self.at(p.y.clamp(lo, hi));
        let q = Vec2::new(p.x / s.y, (p.z - s.w) / s.z);
        let n = self.soft;
        let f = (q.x.abs().powf(n) + q.y.abs().powf(n)).powf(1.0 / n);
        let flat = Vec2::new(p.x, p.z - s.w).length();
        // How wide the oval is that way.
        let wide = if f > 1e-4 { flat / f } else { s.y.min(s.z) };
        let side = (f - 1.0) * wide.min(s.y.max(s.z));
        both(side, (lo - p.y).max(p.y - hi), k)
    }
}

// --- unevenness ------------------------------------------------------------------------

fn hash(i: i32, j: i32, k: i32) -> f32 {
    let mut h = (i as u32).wrapping_mul(0x9E37_79B1) ^ (j as u32).wrapping_mul(0x85EB_CA77) ^ (k as u32).wrapping_mul(0xC2B2_AE3D);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    ((h ^ (h >> 15)) & 0xFF_FFFF) as f32 / 16_777_215.0 * 2.0 - 1.0
}

/// Smooth and random, -1 to 1, about one hill to a unit.
fn noise(p: Vec3) -> f32 {
    let (b, f) = (p.floor(), p - p.floor());
    let u = f * f * (Vec3::splat(3.0) - 2.0 * f);
    let (i, j, k) = (b.x as i32, b.y as i32, b.z as i32);
    let mut v = 0.0;
    for n in 0..8 {
        let (a, b, c) = (n & 1, n >> 1 & 1, n >> 2);
        let w = |o: i32, u: f32| if o == 1 { u } else { 1.0 - u };
        v += hash(i + a, j + b, k + c) * w(a, u.x) * w(b, u.y) * w(c, u.z);
    }
    v
}

/// One fold after another: round crests, narrower valleys.
fn folds(phase: f32) -> f32 {
    let s = phase.sin() * 0.5 + 0.5;
    s.powf(0.75) * 2.0 - 1.0
}

/// Cloth pushed together along a limb: folds that run both ways round it, cross, and die
/// away again, never as rings. `t` runs along the limb, `turn` round it; `fine` folds to a
/// metre, a quarter as many the other way.
fn crumple(q: Vec3, t: f32, turn: f32, fine: f32) -> f32 {
    let wob = noise(q * 15.0) * 1.9 + noise(q * 33.0) * 0.7;
    let gate = |o: f32| step(-0.35, 0.40, noise(q * 11.0 + Vec3::splat(o)));
    let a = folds(t * fine + turn * 2.0 + wob) * gate(0.0);
    let b = folds(t * fine * 0.83 - turn * 3.0 - wob * 1.2 + 1.7) * gate(17.3);
    (a + b * 0.85) * 0.75
}

// --- the person --------------------------------------------------------------------------

/// Where joints are at rest, the other way round: from a place to a limb's own frame.
pub struct Frames {
    to: [Mat4; bones::BONES],
}

impl Frames {
    pub fn new() -> Self {
        Self { to: bones::rest().map(|m| m.inverse()) }
    }

    pub fn local(&self, b: Bone, p: Vec3) -> Vec3 {
        self.to[b as usize].transform_point3(p)
    }
}

const fn pick(right: bool, l: Bone, r: Bone) -> Bone {
    if right { r } else { l }
}

/// The shapes everything is made of, with their numbers worked out once.
pub struct Person {
    pub at: Frames,
    torso: Stack,
    coat: Stack,
    trunks: Stack,
    hood: Stack,
    /// How much thicker than cloth the shell of the hood is, for wider nets.
    thick: f32,
}

impl Person {
    /// For nets `coarse` times as wide as the finest.
    pub fn new(coarse: f32) -> Self {
        Self {
            thick: coarse.max(1.0),
            at: Frames::new(),
            torso: Stack::new(2.35, &[
                [0.780, 0.075, 0.070, 0.004], [0.840, 0.142, 0.104, 0.010], [0.900, 0.163, 0.114, 0.012], [0.960, 0.156, 0.107, 0.009], [1.030, 0.137, 0.096, 0.004], [1.090, 0.130, 0.093, 0.001], [1.160, 0.140, 0.101, -0.003],
                [1.240, 0.158, 0.111, -0.006], [1.315, 0.168, 0.114, -0.005], [1.375, 0.163, 0.104, 0.000], [1.425, 0.122, 0.085, 0.008], [1.465, 0.078, 0.069, 0.013], [1.510, 0.057, 0.061, 0.012], [1.620, 0.054, 0.060, 0.000],
            ]),
            // The jacket hangs from chest and shoulders and is gathered at its hem.
            coat: Stack::new(2.45, &[
                [0.888, 0.177, 0.137, 0.013], [0.914, 0.180, 0.140, 0.013], [0.940, 0.186, 0.146, 0.012], [0.985, 0.181, 0.139, 0.008], [1.050, 0.163, 0.121, 0.003], [1.105, 0.154, 0.114, 0.000], [1.170, 0.162, 0.119, -0.003],
                [1.245, 0.178, 0.127, -0.006], [1.320, 0.188, 0.129, -0.005], [1.380, 0.181, 0.119, 0.000], [1.428, 0.140, 0.102, 0.006], [1.468, 0.108, 0.092, 0.010], [1.510, 0.098, 0.088, 0.010], [1.560, 0.090, 0.086, 0.006],
            ]),
            hood: Stack::new(2.12, &[
                [1.440, 0.172, 0.112, 0.014], [1.480, 0.158, 0.116, 0.018], [1.520, 0.1400, 0.1180, 0.022], [1.565, 0.1250, 0.1185, 0.024], [1.620, 0.1170, 0.1200, 0.023], [1.680, 0.1160, 0.1255, 0.022], [1.730, 0.1115, 0.1240, 0.022],
                [1.770, 0.1010, 0.1150, 0.022], [1.798, 0.0850, 0.0990, 0.023], [1.818, 0.0630, 0.0750, 0.025], [1.830, 0.0360, 0.0450, 0.028], [1.834, 0.0080, 0.0120, 0.029],
            ]),
            trunks: Stack::new(2.4, &[[0.800, 0.080, 0.084, 0.004], [0.850, 0.152, 0.118, 0.010], [0.890, 0.168, 0.124, 0.012], [0.925, 0.164, 0.119, 0.011], [0.965, 0.156, 0.109, 0.009], [1.010, 0.146, 0.102, 0.005], [1.030, 0.142, 0.099, 0.004]]),
        }
    }

    // --- flesh -------------------------------------------------------------------------

    fn arm(&self, p: Vec3, right: bool) -> f32 {
        let q = self.at.local(pick(right, Bone::ArmL, Bone::ArmR), p);
        let o = if right { 1.0 } else { -1.0 };
        let v = |x: f32, y: f32, z: f32| Vec3::new(x * o, y, z);
        let l = bones::UPPER_ARM;
        let mut d = limb(q, v(0.0, 0.0, 0.0), v(0.0, -l, 0.0), 0.043, 0.036);
        d = melt(d, egg(q, v(0.010, -0.040, 0.0), v(0.050, 0.082, 0.055).abs()), 0.03);
        d = melt(d, egg(q, v(0.002, -0.155, -0.014), v(0.036, 0.078, 0.034).abs()), 0.03);
        melt(d, egg(q, v(0.002, -0.150, 0.017), v(0.037, 0.095, 0.032).abs()), 0.03)
    }

    fn forearm(&self, p: Vec3, right: bool) -> f32 {
        let q = self.at.local(pick(right, Bone::ForeL, Bone::ForeR), p);
        let d = limb(q, Vec3::ZERO, Vec3::NEG_Y * bones::FOREARM, 0.036, 0.026);
        melt(d, egg(q, Vec3::new(0.0, -0.070, 0.0), Vec3::new(0.041, 0.085, 0.040)), 0.03)
    }

    fn leg(&self, p: Vec3, right: bool) -> f32 {
        let q = self.at.local(pick(right, Bone::ThighL, Bone::ThighR), p);
        let o = if right { 1.0 } else { -1.0 };
        let l = bones::THIGH;
        let mut d = limb(q, Vec3::ZERO, Vec3::NEG_Y * l, 0.079, 0.050);
        d = melt(d, egg(q, Vec3::new(0.006 * o, -0.170, -0.020), Vec3::new(0.068, 0.175, 0.064)), 0.04);
        d = melt(d, egg(q, Vec3::new(0.0, -0.190, 0.024), Vec3::new(0.058, 0.160, 0.055)), 0.04);
        let s = self.at.local(pick(right, Bone::ShinL, Bone::ShinR), p);
        let mut e = limb(s, Vec3::ZERO, Vec3::new(0.0, -bones::SHIN, 0.006), 0.047, 0.032);
        e = melt(e, egg(s, Vec3::new(0.0, -0.120, 0.028), Vec3::new(0.047, 0.115, 0.042)), 0.03);
        e = melt(e, egg(s, Vec3::new(0.0, 0.004, -0.022), Vec3::new(0.038, 0.048, 0.032)), 0.02);
        melt(d, e, 0.03)
    }

    fn trunk(&self, p: Vec3) -> f32 {
        let m = Vec3::new(p.x.abs(), p.y, p.z);
        let mut d = self.torso.far(p, 0.02);
        // Neck to shoulder, chest, shoulder blades and the seat.
        d = melt(d, limb(m, Vec3::new(0.030, 1.492, 0.020), Vec3::new(0.167, 1.414, 0.006), 0.036, 0.036), 0.05);
        d = melt(d, egg(m, Vec3::new(0.066, 1.312, -0.076), Vec3::new(0.074, 0.056, 0.038)), 0.05);
        d = melt(d, egg(m, Vec3::new(0.084, 1.290, 0.070), Vec3::new(0.066, 0.100, 0.038)), 0.05);
        melt(d, egg(m, Vec3::new(0.066, 0.905, 0.066), Vec3::new(0.076, 0.080, 0.064)), 0.05)
    }

    /// Skull, jaw and neck. The face looks toward -Z.
    pub fn head(&self, p: Vec3) -> f32 {
        let m = Vec3::new(p.x.abs(), p.y, p.z);
        let v = Vec3::new;
        let mut d = egg(p, v(0.0, 1.708, 0.012), v(0.0745, 0.098, 0.0945));
        // From the cheekbones down to the chin.
        d = melt(d, egg(p, v(0.0, 1.640, -0.028), v(0.0590, 0.066, 0.0640)), 0.035);
        d = melt(d, limb(m, v(0.044, 1.612, -0.004), v(0.012, 1.586, -0.066), 0.018, 0.015), 0.030);
        d = melt(d, egg(m, v(0.044, 1.654, -0.056), v(0.024, 0.018, 0.024)), 0.022);
        // Brow, and the hollows of the eyes under it.
        d = melt(d, limb(m, v(0.0, 1.700, -0.080), v(0.046, 1.700, -0.064), 0.011, 0.010), 0.020);
        d = carve(d, egg(m, v(0.031, 1.681, -0.094), v(0.021, 0.012, 0.018)), 0.014);
        d = melt(d, limb(p, v(0.0, 1.690, -0.084), v(0.0, 1.654, -0.0985), 0.0065, 0.0082), 0.014);
        d = melt(d, egg(m, v(0.0085, 1.649, -0.092), v(0.0080, 0.0065, 0.0085)), 0.008);
        // Ears, mostly under the hood.
        d = melt(d, egg(m, v(0.0760, 1.672, 0.012), v(0.0070, 0.030, 0.018)), 0.010);
        melt(d, limb(p, v(0.0, 1.470, 0.014), v(0.0, 1.610, 0.004), 0.058, 0.054), 0.030)
    }

    /// A hand in its own frame, as a right hand: from the wrist, +Y to the fingertips, +Z
    /// its back, the thumb toward -X. Loosely curled, no finger quite like the next.
    pub fn hand(q: Vec3) -> f32 {
        let v = Vec3::new;
        let mut d = slab(q, v(0.0, 0.046, 0.0), v(0.0375, 0.048, 0.0128), 0.0125);
        d = melt(d, limb(q, v(0.0, -0.045, 0.001), v(0.0, 0.012, 0.001), 0.0262, 0.0235).max(q.z.abs() - 0.0205), 0.022);
        // Ball of the thumb, heel of the hand, and the knuckles.
        d = melt(d, limb(q, v(-0.014, 0.016, -0.008), v(-0.031, 0.044, -0.013), 0.0165, 0.0135), 0.014);
        d = melt(d, limb(q, v(0.020, 0.012, -0.007), v(0.027, 0.056, -0.007), 0.0140, 0.0115), 0.014);
        d = melt(d, Self::fingers(q), 0.0085);
        melt(d, Self::thumb(q), 0.010)
    }

    pub fn fingers(q: Vec3) -> f32 {
        let mut all = f32::MAX;
        for f in 0..4 {
            all = all.min(Self::finger(q, f).0);
        }
        all
    }

    /// Distance to one finger, and how far along it that is: 0 at the knuckle, 1 to 3 at
    /// the ends of its bones.
    fn finger(q: Vec3, f: usize) -> (f32, f32) {
        let v = Vec3::new;
        let (x, y, fan) = [(-0.0288, 0.0865, -0.060), (-0.0098, 0.0920, -0.012), (0.0092, 0.0890, 0.034), (0.0270, 0.0800, 0.092)][f];
        let long = [[0.0425, 0.0260, 0.0205], [0.0465, 0.0290, 0.0215], [0.0435, 0.0275, 0.0212], [0.0335, 0.0210, 0.0185]][f];
        let thick = [1.0, 1.03, 0.98, 0.87][f];
        let curl = [0.24, 0.30, 0.36, 0.44][f];
        let mut a = v(x, y, 0.0015);
        let mut best = (f32::MAX, 0.0);
        let mut bend = 0.0f32;
        let mut d = f32::MAX;
        for (j, l) in long.into_iter().enumerate() {
            bend -= curl * [0.75, 1.45, 0.95][j];
            let dir = v(fan * (1.0 - 0.3 * j as f32), bend.cos(), bend.sin()).normalize();
            let b = a + dir * l;
            let (r1, r2) = ([0.0096, 0.0087, 0.0079][j] * thick, [0.0087, 0.0079, 0.0066][j] * thick);
            let e = limb(q, a, b, r1, r2);
            let t = ((q - a).dot(dir) / l).clamp(0.0, 1.0);
            if e < best.0 {
                best = (e, j as f32 + t);
            }
            d = melt(d, e, 0.004);
            // A little wider where it bends.
            d = melt(d, egg(q, a, Vec3::splat([0.0102, 0.0094, 0.0084][j] * thick)), 0.005);
            a = b;
        }
        (d, best.1)
    }

    fn thumb(q: Vec3) -> f32 {
        let v = Vec3::new;
        let (a, b, c, e) = (v(-0.026, 0.030, -0.010), v(-0.0445, 0.060, -0.022), v(-0.0530, 0.086, -0.036), v(-0.0535, 0.106, -0.050));
        let d = melt(limb(q, a, b, 0.0145, 0.0110), limb(q, b, c, 0.0112, 0.0098), 0.006);
        melt(d, limb(q, c, e, 0.0100, 0.0078), 0.005)
    }

    // --- clothes -----------------------------------------------------------------------

    /// How far cloth stands off at a place on the trunk: hanging from the chest, drawn
    /// together at the waist, never twice alike.
    fn drape(p: Vec3) -> f32 {
        let turn = p.x.atan2(-p.z);
        let wob = noise(p * 9.0) * 1.6 + noise(p * 21.0) * 0.6;
        let gate = |o: f32| step(-0.30, 0.45, noise(p * 6.5 + Vec3::splat(o)));
        // Gathers above the hem: short upright pleats.
        let gather = near(p.y, 0.955, 0.050) * folds(turn * 13.0 + wob * 1.9) * gate(3.0) * 0.0030;
        // Slack that falls from the chest and is caught at the waist, slanting both ways.
        let side = p.x.abs();
        let slack = near(p.y, 1.085, 0.110) * (folds(p.y * 66.0 + side * 34.0 + wob * 2.0) * gate(0.0) + folds(p.y * 58.0 - p.x * 40.0 - wob * 1.7) * gate(9.1) * 0.7) * 0.0036;
        // From under the arm across the ribs.
        let pull = near(p.y, 1.250, 0.120) * step(0.060, 0.150, side) * folds((p.y + side * 1.05) * 78.0 + wob * 1.8) * gate(5.7) * 0.0040;
        // Across the shoulder blades, hardly there.
        let back = step(0.02, 0.08, p.z) * near(p.y, 1.36, 0.10) * folds(p.y * 70.0 + (p.x * 7.0).cos() * 2.0 + wob) * 0.0016;
        gather + slack + pull + back + noise(p * 13.0) * 0.0013
    }

    /// The same for a sleeve, `t` from the shoulder or the elbow down, in the limb's frame.
    fn sleeve_folds(q: Vec3, t: f32, upper: bool) -> f32 {
        let turn = q.x.atan2(q.z);
        // Bunched on the inside of the elbow.
        let inner = 0.35 + 0.65 * step(-0.5, 0.9, -(turn.cos()));
        let soft = noise(q * 23.0) * 0.0009;
        if upper {
            let low = near(t, bones::UPPER_ARM - 0.010, 0.110) * inner * crumple(q, t, turn, 118.0) * 0.0056;
            // Pulled from the armpit across the arm.
            let high = near(t, 0.085, 0.085) * folds(t * 62.0 + turn * 2.0 + noise(q * 14.0) * 2.4) * step(-0.4, 0.4, noise(q * 9.0)) * 0.0032;
            low + high + soft
        } else {
            let bend = near(t, 0.012, 0.090) * inner * crumple(q + Vec3::splat(3.1), t, turn, 116.0) * 0.0054;
            // Pushed up a little at the wrist.
            let cuff = near(t, 0.168, 0.062) * crumple(q + Vec3::splat(7.7), t, turn, 128.0) * 0.0050;
            bend + cuff + soft
        }
    }

    fn sleeve(&self, p: Vec3, right: bool) -> f32 {
        let l = bones::UPPER_ARM;
        let q = self.at.local(pick(right, Bone::ArmL, Bone::ArmR), p);
        let o = if right { 1.0 } else { -1.0 };
        let mut up = limb(q, Vec3::new(0.0, -0.005, 0.0), Vec3::NEG_Y * l, 0.0560, 0.0465);
        up = melt(up, egg(q, Vec3::new(0.012 * o, -0.046, 0.0), Vec3::new(0.0575, 0.092, 0.0620)), 0.03);
        up -= Self::sleeve_folds(q, -q.y, true) * step(0.0, 0.04, -q.y);
        let f = self.at.local(pick(right, Bone::ForeL, Bone::ForeR), p);
        let mut lo = limb(f, Vec3::ZERO, Vec3::NEG_Y * 0.205, 0.0465, 0.0370);
        lo = melt(lo, egg(f, Vec3::new(0.0, -0.170, 0.0), Vec3::new(0.0385, 0.050, 0.0375)), 0.02);
        lo -= Self::sleeve_folds(f, -f.y, false);
        // The cuff: a snug band, ribbed.
        let cuff = both(limb(f, Vec3::NEG_Y * 0.10, Vec3::NEG_Y * 0.300, 0.0345, 0.0318) - (f.x.atan2(f.z) * 15.0).sin() * 0.0010, (f.y + 0.198).max(-0.236 - f.y), 0.005);
        let lo = both(lo, -0.205 - f.y, 0.008);
        melt(melt(up, lo, 0.022), cuff, 0.004)
    }

    /// The trunk of the jacket, without sleeves and hood.
    fn coat_body(&self, p: Vec3) -> f32 {
        let m = Vec3::new(p.x.abs(), p.y, p.z);
        let mut d = self.coat.far(p, 0.012);
        d = melt(d, limb(m, Vec3::new(0.030, 1.490, 0.018), Vec3::new(0.166, 1.418, 0.005), 0.050, 0.049), 0.05);
        d = melt(d, self.trunk(p).max(0.900 - p.y) - 0.0085, 0.03);
        d -= Self::drape(p);
        // The hem: a flat band under the gathers.
        let hem = both(self.coat.far(Vec3::new(p.x, 0.905, p.z), 0.01) + 0.0010, (0.884 - p.y).max(p.y - 0.922), 0.007);
        melt(d, hem, 0.003)
    }

    /// Seams, sewn in from outside: a groove with a soft edge on either side.
    fn seams(&self, p: Vec3) -> f32 {
        let mut g = 0.0f32;
        let groove = |d: f32| (-(d / 0.0046).powi(2)).exp();
        // Over the shoulders, front and back.
        let front = p.z < 0.0;
        g = g.max(groove(Self::yoke(p)) * step(0.150, 0.120, p.x.abs()));
        // Down the flanks, a little to the front.
        let flank = p.z + 0.030 - (p.y - 1.10) * 0.10;
        g = g.max(groove(flank) * step(0.08, 0.12, p.x.abs()) * step(1.300, 1.270, p.y) * step(0.930, 0.945, p.y));
        // Slanting pockets, closed by a zip.
        if front {
            g = g.max(1.25 * groove(Self::pocket(p)));
        }
        g * 0.0024
    }

    /// The jacket is made of two cloths: stone for the body, and slate for the hood, the
    /// shoulders and a panel down the flanks and under the arms. Below zero is slate.
    fn slate(&self, p: Vec3) -> f32 {
        let right = p.x > 0.0;
        let q = self.at.local(pick(right, Bone::ArmL, Bone::ArmR), p);
        let arm = self.trunk(p) - self.arm(p, right) > 0.0 && -q.y > 0.02;
        // Down the arm the yoke ends a hand below the shoulder, slanting.
        if arm {
            let cuff = 0.456 - (bones::UPPER_ARM - self.at.local(pick(right, Bone::ForeL, Bone::ForeR), p).y);
            return (-q.y - 0.105 - q.z * 0.25).min(cuff);
        }
        let flank = (-(p.z + 0.030 - (p.y - 1.10) * 0.10)).max(p.z - 0.075 + (p.y - 1.10) * 0.05).max(0.110 - p.x.abs());
        (-Self::yoke(p)).min(flank).min(p.y - 0.922)
    }

    /// Height above the seam where the cloth of the shoulders ends: lower in front.
    fn yoke(p: Vec3) -> f32 {
        let x = p.x.abs();
        p.y - (1.372 - (x - 0.02).max(0.0) * 0.20).lerp(1.392 - x * 0.12, step(-0.05, 0.05, p.z))
    }

    /// Across the opening of a pocket, a long way off anywhere else.
    fn pocket(p: Vec3) -> f32 {
        let (a, b) = (Vec2::new(0.128, 1.062), Vec2::new(0.100, 0.958));
        let q = Vec2::new(p.x.abs(), p.y) - a;
        let way = b - a;
        let t = q.dot(way) / way.length_squared();
        if (0.0..=1.0).contains(&t) { (q - way * t).length() } else { 1.0 }
    }

    /// The jacket's front closes a little off the middle and slants to the hem.
    pub fn zip_line(y: f32) -> f32 {
        0.012 - (1.52 - y) * 0.035
    }

    /// Hood up: loose over the head, slumped at the nape and lying on the shoulders. The
    /// hollow in it is the same shape, a cloth's thickness smaller all round.
    fn hood_out(&self, p: Vec3, hollow: bool) -> f32 {
        let mid = Vec3::new(0.0, 1.672, 0.020);
        let q = if hollow { mid + (p - mid) * (Vec3::ONE + Vec3::new(0.115, 0.095, 0.105) * self.thick) } else { p };
        let turn = p.x.atan2(p.z);
        let wob = noise(p * 10.0) * 1.8 + noise(p * 24.0) * 0.5;
        // Heavy folds where it slumps, deepest behind, swinging down to the throat.
        let behind = turn.cos() * 0.5 + 0.5;
        let sag = p.y + 0.030 * behind;
        let nape = near(sag, 1.572, 0.085) * (0.40 + 0.60 * behind) * folds(sag * 96.0 + turn.abs() * 0.9 + wob * 0.9) * 0.0082;
        // Drawn from the crown down to the shoulders, and slack over the top.
        let side = near(p.y, 1.680, 0.110) * step(-0.055, 0.010, p.z) * folds(p.z * 44.0 + p.y * 30.0 + wob * 1.5) * 0.0034;
        let crown = step(1.735, 1.800, p.y) * folds(p.z * 50.0 + p.x.abs() * 20.0 + wob * 1.3) * 0.0020;
        // Two halves sewn together over the middle, the cloth a little puckered along it.
        let over = step(-0.030, 0.010, p.z) * step(1.500, 1.540, p.y);
        let seam = over * ((0.55 + 0.45 * noise(Vec3::new(3.0, p.y * 70.0, p.z * 70.0))) * near(p.x.abs(), 0.0115, 0.0095) * 0.0024 - near(p.x, 0.0, 0.0065) * 0.0034);
        let mut d = self.hood.far(q, 0.02) / if hollow { 1.10 } else { 1.0 };
        if !hollow {
            // More cloth than a head needs: the rest hangs in a fold at the nape.
            d = melt(d, egg(p, Vec3::new(0.0, 1.560, 0.098), Vec3::new(0.088, 0.040, 0.050)), 0.050);
        }
        d - (nape + side + crown + seam) * if hollow { 0.7 } else { 1.0 }
    }

    /// The opening, seen from the front; below zero inside it. An arch over the brow that
    /// comes together at the throat.
    fn opening(p: Vec3) -> f32 {
        let y = p.y - 1.672;
        let (tall, n) = if y > 0.0 { (0.0900, 2.3) } else { (0.1480, 1.75) };
        let q = Vec2::new(p.x / 0.0800, y / tall);
        let f = (q.x.abs().powf(n) + q.y.abs().powf(n)).powf(1.0 / n);
        let d = (f - 1.0) * 0.080;
        both(d, p.z + 0.012, 0.010)
    }

    pub fn jacket(&self, p: Vec3) -> f32 {
        let mut d = self.coat_body(p) + self.seams(p);
        // Placket under the zip.
        if p.z < -0.02 {
            let x = p.x - Self::zip_line(p.y);
            d -= 0.0022 * near(x, 0.0, 0.017) * step(0.905, 0.930, p.y) * step(1.585, 1.560, p.y);
        }
        d = melt(d, self.sleeve(p, p.x > 0.0), 0.045);
        if p.y < 1.40 {
            return d;
        }
        // The hood grows out of the shoulders.
        d = melt(d, self.hood_out(p, false), 0.034);
        // Hollow: room for a head and a neck.
        // Not under the shoulders, where there is no hood over it any more.
        let room = both(self.hood_out(p, true), 1.500 - p.y + (p.x.abs() - 0.070).max(0.0) * 1.1, 0.020);
        d = carve(d, room, 0.007);
        let rim = Self::opening(p);
        d = carve(d, rim, 0.010);
        // The brim is hemmed: a thicker edge, with a line of thread behind it.
        if p.z < 0.02 {
            d -= 0.0030 * near(rim, 0.007, 0.013);
            d += 0.0016 * near(rim, 0.0230, 0.0062);
        }
        d
    }

    /// Two cords out of the hood, with their ends.
    pub fn cords(&self, p: Vec3) -> f32 {
        let mut d = f32::MAX;
        for (s, long) in [(-1.0f32, 0.150), (1.0, 0.132)] {
            // They lie on the chest wherever that is.
            let x = s * (0.030 + (1.520 - p.y).max(0.0) * 0.10) + (p.y * 40.0 + s).sin() * 0.0016;
            let y = p.y.clamp(1.520 - long, 1.520);
            let off = Vec2::new(p.x - x, p.y - y).length();
            if off > 0.010 {
                d = d.min(off - 0.004);
                continue;
            }
            let front = self.front(x, y);
            let r = if p.y < 1.520 - long + 0.016 { 0.0034 } else { 0.0023 };
            d = d.min((p - Vec3::new(x, y, front - 0.0022)).length() - r);
        }
        d
    }

    /// Where the front of the jacket is at a place seen from before it.
    fn front(&self, x: f32, y: f32) -> f32 {
        let mut z = -0.210;
        for _ in 0..14 {
            z += self.jacket(Vec3::new(x, y, z)).clamp(0.0003, 0.03) * 0.9;
        }
        z
    }

    /// The jacket as one's own eyes see it, without sleeves and hood.
    pub fn vest(&self, p: Vec3) -> f32 {
        let mut d = self.coat_body(p) + self.seams(p);
        if p.z < -0.02 {
            let x = p.x - Self::zip_line(p.y);
            d -= 0.0022 * near(x, 0.0, 0.017) * step(0.905, 0.930, p.y);
        }
        d = melt(d, self.hood_out(p, false), 0.034);
        both(d, p.y - 1.500, 0.010)
    }

    pub fn trousers(&self, p: Vec3) -> f32 {
        let right = p.x > 0.0;
        let o = if right { 1.0 } else { -1.0 };
        let wob = noise(p * 12.0) * 1.6 + noise(p * 29.0) * 0.5;
        let mut seat = self.trunks.far(p, 0.02);
        seat = melt(seat, self.trunk(p).max(p.y - 1.03) - 0.008, 0.02);
        // A slightly low crotch, and creases that run from it to the hips.
        seat = melt(seat, egg(p, Vec3::new(0.0, 0.842, 0.004), Vec3::new(0.068, 0.050, 0.074)), 0.04);
        let one = |right: bool| {
            let q = self.at.local(pick(right, Bone::ThighL, Bone::ThighR), p);
            let s = self.at.local(pick(right, Bone::ShinL, Bone::ShinR), p);
            let (t, u) = (-q.y, -s.y);
            let turn = q.x.atan2(-q.z);
            let shin_turn = s.x.atan2(-s.z);
            let mut up = limb(q, Vec3::ZERO, Vec3::NEG_Y * bones::THIGH, 0.0860, 0.0585);
            up = melt(up, self.leg(p, right) - 0.0085, 0.02);
            // Creases at the groin, slack above the knee and behind it.
            up -= near(t, 0.055, 0.075) * folds(t * 88.0 - turn.abs() * 1.8 + wob * 1.4) * 0.0032;
            up -= near(t, 0.360, 0.100) * (0.25 + 0.75 * step(0.9, 2.4, turn.abs())) * crumple(q, t, turn, 96.0) * 0.0056;
            up -= near(t, 0.200, 0.140) * folds(t * 40.0 + turn * 2.0 + wob * 1.9) * step(-0.3, 0.4, noise(q * 8.0)) * 0.0030;
            // The leg ends inside the cuff and not in the shoe.
            let up = both(up, t - 0.540, 0.010);
            let mut lo = limb(s, Vec3::ZERO, Vec3::new(0.0, -0.300, 0.006), 0.0585, 0.0425);
            lo = melt(lo, self.leg(p, right) - 0.0080, 0.02);
            lo = melt(lo, egg(s, Vec3::new(0.0, -0.285, 0.006), Vec3::new(0.0470, 0.050, 0.0485)), 0.02);
            lo -= near(u, 0.020, 0.090) * step(0.9, 2.4, shin_turn.abs()) * crumple(s + Vec3::splat(5.0), u, shin_turn, 100.0) * 0.0052;
            lo -= near(u, 0.150, 0.110) * folds(u * 44.0 - shin_turn * 2.0 + wob * 1.8) * step(-0.3, 0.4, noise(s * 8.0)) * 0.0026;
            // Stacked above the cuff.
            lo -= near(u, 0.262, 0.075) * crumple(s + Vec3::splat(11.0), u, shin_turn, 108.0) * 0.0062;
            // Sewn-in pleats over the knee let it bend.
            let front = step(1.15, 0.65, shin_turn.abs()) * near(u, 0.012, 0.070);
            lo -= front * (((u - 0.012) * TAU / 0.0215).cos() * 0.5 + 0.5).powf(1.6) * 0.0034;
            let cuff = both(limb(s, Vec3::NEG_Y * 0.20, Vec3::new(0.0, -0.40, 0.006), 0.0415, 0.0375) - (shin_turn * 16.0).sin() * 0.0010, (0.3175 - u).max(u - 0.352), 0.005);
            let lo = both(lo, u - 0.324, 0.008);
            let mut d = melt(melt(up, lo, 0.020), cuff, 0.004);
            // A flat pocket on the outside of the thigh, with its flap.
            let c = Vec3::new(o * 0.072, -0.205, 0.004);
            let shell = self.leg(p, right) - 0.0155;
            let sheet = |half: Vec2, mid: f32, lift: f32| both(shell - lift, slab(Vec3::new(0.0, q.y, q.z), Vec3::new(0.0, mid, c.z), Vec3::new(1.0, half.x, half.y), 0.012), 0.004).max(-q.x * if right { 1.0 } else { -1.0 } + 0.012);
            d = melt(d, sheet(Vec2::new(0.074, 0.058), -0.215, 0.0), 0.004);
            d = melt(d, sheet(Vec2::new(0.022, 0.061), -0.158, 0.0030), 0.003);
            // The outer seam.
            d + 0.0014 * (-((q.z - 0.004) / 0.0028).powi(2)).exp() * step(0.02, 0.04, q.x * o) * step(0.30, 0.33, t)
        };
        let legs = one(right);
        // Close to the middle the other leg counts as well.
        let legs = if p.x.abs() < 0.05 { legs.min(one(!right)) } else { legs };
        let d = melt(seat, legs, 0.045) - near(p.y, 0.875, 0.055) * step(-0.02, -0.07, p.z) * folds((p.x.abs() * 0.8 + p.y) * 110.0 + wob) * 0.0024;
        both(d, p.y - 1.010, 0.008)
    }

    /// A tube of knit over the neck and the lower half of the face.
    pub fn gaiter(&self, p: Vec3) -> f32 {
        let wob = noise(p * 16.0) * 1.6;
        let mut d = self.head(p) - 0.0042;
        // It does not follow nostrils and lips, but spans them.
        d = melt(d, limb(p, Vec3::new(0.0, 1.662, -0.0760), Vec3::new(0.0, 1.600, -0.0560), 0.0215, 0.0290), 0.040);
        d = melt(d, egg(p, Vec3::new(0.0, 1.640, -0.050), Vec3::new(0.0500, 0.042, 0.0480)), 0.030);
        d -= near(p.y, 1.530, 0.055) * folds(p.y * 165.0 + p.x * 20.0 + wob * 1.6) * 0.0026;
        d -= near(p.y, 1.605, 0.030) * step(0.02, 0.05, p.x.abs()) * folds((p.y + p.x.abs() * 0.5) * 190.0 + wob * 1.4) * 0.0014;
        // Up over the bridge of the nose, lower toward the ears.
        let top = 1.6760 - (p.x.abs() * 7.0).min(1.0).powf(1.4) * 0.016 + (p.z + 0.09).max(0.0) * 0.05;
        both(d, (p.y - top).max(1.480 - p.y), 0.0035)
    }

    /// Slim wrap-around shades: the lens, or the frame along its upper edge.
    pub fn shades(p: Vec3, frame: bool) -> f32 {
        let m = Vec3::new(p.x.abs(), p.y, p.z);
        let c = Vec3::new(0.0, 1.6835, 0.004);
        let q = m - c;
        // Bent round the face, leaning in a little at the bottom.
        let (rx, rz) = (0.0800 + q.y * 0.10, 0.1035 + q.y * 0.16);
        let e = Vec2::new(q.x / rx, q.z / rz);
        let f = e.length();
        let wide = if f > 1e-4 { Vec2::new(q.x, q.z).length() / f } else { rx };
        // Thicker inward, where nobody sees it.
        let shell = both((f - 1.0) * wide - 0.0014, -(f - 1.0) * wide - 0.0060, 0.0010);
        // How far round it goes, 0 in front.
        let a = q.x.atan2(-q.z);
        let round = step(0.1, 1.45, a);
        let (top, low) = (0.0150 - 0.0065 * round, 0.0200 - 0.0140 * round - 0.0065 * near(q.x, 0.0, 0.016));
        if frame {
            let bar = Vec2::new((f - 1.0) * wide, q.y - top - 0.0004).length() - 0.0028;
            return both(bar, (a - 1.62) * 0.09, 0.003);
        }
        both(shell, (q.y - top).max(-low - q.y).max((a - 1.50) * 0.09), 0.0022)
    }

    /// A narrow strap from the right shoulder across to the left hip, with a flat pouch
    /// high on the back.
    pub fn sling(&self, p: Vec3, pouch: bool) -> f32 {
        let trunk = melt(self.coat_body(p), self.hood_out(p, false), 0.034);
        // The plane it runs in.
        let (a, b) = (Vec2::new(0.100, 1.470), Vec2::new(-0.172, 1.000));
        let along = (b - a).normalize();
        let off = (Vec2::new(p.x, p.y) - a).perp_dot(along);
        if pouch {
            // Lies along the strap, on the back.
            let mid = Vec2::new(-0.026, 1.262);
            let q = Vec2::new(p.x, p.y) - mid;
            let (u, w) = (q.dot(along), q.perp_dot(along));
            let round = slab(Vec3::new(u, w, 0.0), Vec3::ZERO, Vec3::new(0.112, 0.060, 1.0), 0.034);
            let bag = both(both(trunk - 0.036 + (u / 0.112).powi(4) * 0.014 + (w / 0.06).powi(4) * 0.010, 0.002 - trunk, 0.004), round, 0.016);
            let bag = bag.max(0.02 - p.z);
            // A zip along its upper side.
            return bag + 0.0016 * (-((w - 0.030) / 0.0026).powi(2)).exp();
        }
        let wide = off.abs() - 0.0128;
        let band = both((trunk - 0.0036).abs() - 0.0027, wide, 0.0022);
        both(band, (p.y - 1.545).max(0.945 - p.y), 0.003)
    }

    /// The outside of the jacket, sleeves, hood and all, for whatever lies on it.
    fn outside(&self, p: Vec3) -> f32 {
        melt(melt(self.coat_body(p), self.sleeve(p, p.x > 0.0), 0.045), self.hood_out(p, false), 0.034)
    }

    /// Straps of a pack: over both shoulders, down the chest and back under the arms.
    pub fn straps(&self, p: Vec3) -> f32 {
        let trunk = self.outside(p);
        let m = Vec3::new(p.x.abs(), p.y, p.z);
        let shell = (trunk - 0.0048).abs() - 0.0040;
        // Padded in front, a thin web below.
        let line = 0.104 + 0.030 * step(1.36, 1.14, p.y) + 0.056 * step(1.380, 1.475, p.y);
        // Over the shoulder, not up the side of the hood.
        let front = both(shell, (m.x - line).abs() - 0.0190, 0.0040).max(1.150 - p.y).max((p.z - 0.075).min(1.400 - p.y)).max(p.y - 1.530);
        let web = both((trunk - 0.0032).abs() - 0.0026, (p.y - 1.145 - (p.z + 0.10) * 0.10).abs() - 0.0085, 0.0020).max(if p.z > 0.02 { 0.050 } else { line - 0.012 } - m.x).max(p.x.abs() - 0.215);
        // A slim strap across the chest.
        let across = both((trunk - 0.0036).abs() - 0.0026, (p.y - 1.300).abs() - 0.0062, 0.0020).max(m.x - line).max(p.z + 0.03);
        front.min(web).min(across)
    }

    /// Lower arm of the jacket for one's own eyes, in the frame of the hand: the elbow is far
    /// down -Y, the cuff ends at the wrist.
    pub fn own_sleeve(q: Vec3) -> f32 {
        let v = Vec3::new;
        let t = -q.y;
        let turn = q.x.atan2(q.z);
        let mut d = limb(q, v(0.0, -0.020, 0.0), v(0.0, -0.250, 0.0), 0.0355, 0.0465);
        d = melt(d, limb(q, v(0.0, -0.250, 0.0), v(0.0, -0.620, 0.012), 0.0465, 0.0560), 0.03);
        d = melt(d, egg(q, v(0.0, -0.085, 0.0), v(0.0390, 0.050, 0.0380)), 0.02);
        let folds = near(t, 0.082, 0.062) * crumple(q + Vec3::splat(7.7), t, turn, 128.0) * 0.0052 + near(t, 0.240, 0.100) * crumple(q + Vec3::splat(3.1), t, turn, 112.0) * 0.0056 + near(t, 0.160, 0.080) * crumple(q + Vec3::splat(1.7), t, turn, 70.0) * 0.0026;
        d -= folds + noise(q * 23.0) * 0.0009;
        let d = both(d, 0.052 - t, 0.008);
        let cuff = both(limb(q, v(0.0, 0.040, 0.0), v(0.0, -0.150, 0.0), 0.0315, 0.0345) - (turn * 17.0).sin() * 0.0010, (0.018 - t).max(t - 0.060), 0.005);
        both(melt(d, cuff, 0.004), t - 0.560, 0.01)
    }

    // --- shoes ----------------------------------------------------------------------------

    /// In the foot's frame, as a right foot: the ankle at the origin, the sole at
    /// `-ANKLE`, toes toward -Z. The outline of the sole: round heel, drawn in at the arch,
    /// widest at the ball, a full toe that leans in.
    fn sole_edge(q: Vec3, grow: f32) -> f32 {
        const C: [(f32, f32, f32); 5] = [(0.000, 0.0310, 0.0335), (0.0015, -0.0300, 0.0318), (0.0045, -0.1020, 0.0435), (0.0020, -0.1360, 0.0440), (-0.0050, -0.1660, 0.0360)];
        let p = Vec3::new(q.x, 0.0, q.z);
        let mut d = f32::MAX;
        for w in C.windows(2) {
            let v = |c: (f32, f32, f32)| Vec3::new(c.0, 0.0, c.1);
            d = melt(d, limb(p, v(w[0]), v(w[1]), w[0].2, w[1].2), 0.012);
        }
        d - grow
    }

    fn toe_spring(z: f32) -> f32 {
        0.0135 * ((-z - 0.125) / 0.080).max(0.0).powi(2) + 0.0060 * ((z - 0.030) / 0.036).max(0.0).powi(2)
    }

    /// Foam: high under the heel, rockered, with a carved line along its side.
    pub fn midsole(q: Vec3) -> f32 {
        let g = -bones::ANKLE;
        let low = g + 0.0055 + Self::toe_spring(q.z);
        let high = g + 0.0400 - 0.0130 * step(0.010, -0.130, q.z) + Self::toe_spring(q.z) * 0.75 + 0.0050 * step(0.040, 0.066, q.z);
        let k = ((q.y - low) / (high - low)).clamp(0.0, 1.0);
        // Widest low down, drawn in under the upper; the line rises toward the heel.
        let line = 0.42 + 0.22 * step(-0.10, 0.05, q.z);
        let grow = 0.0072 - 0.0048 * k * k - 0.0030 * near(k, line, 0.30);
        let d = both(Self::sole_edge(q, grow), (low - q.y).max(q.y - high), 0.0075);
        // Bevelled at the back of the heel.
        both(d, (q.z - 0.066) * 0.80 + (low + 0.004 - q.y) * 0.60, 0.008)
    }

    pub fn outsole(q: Vec3) -> f32 {
        let low = -bones::ANKLE + Self::toe_spring(q.z);
        let d = both(both(Self::sole_edge(q, 0.0050), (low - q.y).max(q.y - low - 0.0080), 0.003), (q.z - 0.060) * 0.80 + (low + 0.002 - q.y) * 0.60, 0.004);
        // Cut into lugs across, and one line lengthways.
        let cut = ((q.z * TAU / 0.0225 + (q.x * 42.0).abs()).cos() * 0.5 + 0.5).powf(3.0);
        let line = (-((q.x - 0.002) / 0.0042).powi(2)).exp();
        d + 0.0034 * cut.max(line) * step(low + 0.0060, low + 0.0010, q.y)
    }

    pub fn upper(q: Vec3) -> f32 {
        let v = Vec3::new;
        let g = -bones::ANKLE;
        let mut d = egg(q, v(0.000, g + 0.058, 0.026), v(0.0325, 0.062, 0.0420));
        d = melt(d, egg(q, v(0.002, g + 0.054, -0.040), v(0.0350, 0.056, 0.0720)), 0.035);
        // Ball of the foot and a rounded toe box.
        d = melt(d, egg(q, v(0.004, g + 0.040, -0.110), v(0.0415, 0.036, 0.0640)), 0.030);
        d = melt(d, egg(q, v(0.000, g + 0.036, -0.152), v(0.0375, 0.028, 0.0440)), 0.024);
        d = melt(d, limb(q, v(0.000, g + 0.080, -0.002), v(0.000, g + 0.120, 0.007), 0.0355, 0.0385), 0.022);
        // Padded round the ankle.
        let ring = Vec2::new(Vec2::new(q.x, (q.z - 0.004) * 0.86).length() - 0.0360, q.y - g - 0.106).length() - 0.0072;
        d = melt(d, ring, 0.010);
        // Heel counter and toe guard: a layer more; an eyestay either side of the laces.
        d -= 0.0022 * step(0.004, 0.016, q.z + (q.y - g - 0.05) * 0.35) * step(g + 0.096, g + 0.082, q.y);
        d -= 0.0020 * step(-0.150, -0.162, q.z + (q.x * 9.0).powi(2) * 0.030 - (q.y - g - 0.03).max(0.0) * 0.8);
        let stay = (q.x - 0.002).abs() - 0.0205;
        d -= 0.0022 * near(stay, 0.004, 0.0100) * step(-0.116, -0.100, q.z) * step(0.004, -0.010, q.z);
        // Side panel, slanting.
        let slant = q.z + 0.040 + (q.y - g - 0.05) * 0.95;
        d -= 0.0018 * near(slant, 0.0, 0.019) * step(0.018, 0.028, (q.x - 0.002).abs());
        d = both(d, g + 0.024 - q.y, 0.004);
        // The opening round the ankle, lower at the sides, a pull tab behind.
        let mouth = q.y - (g + 0.1090 + 0.014 * step(0.012, 0.044, q.z) + 0.010 * step(-0.010, -0.040, q.z));
        d = both(d, mouth, 0.006);
        carve(d, limb(q, v(0.0, g + 0.085, 0.003), v(0.0, g + 0.170, 0.006), 0.0300, 0.0330), 0.005)
    }

    pub fn tongue(q: Vec3) -> f32 {
        let v = Vec3::new;
        let g = -bones::ANKLE;
        let strip = limb(q, v(0.002, g + 0.083, -0.098), v(0.002, g + 0.115, -0.044), 0.0170, 0.0185);
        let up = limb(q, v(0.002, g + 0.115, -0.044), v(0.001, g + 0.146, -0.033), 0.0185, 0.0175);
        let d = melt(strip, up, 0.012);
        // Flat, and only its upper side.
        let slope = (q - v(0.002, g + 0.106, -0.056)).dot(v(0.0, 0.86, -0.51));
        both(both(d, slope - 0.0070, 0.004), -slope - 0.010, 0.004)
    }

    pub fn laces(q: Vec3) -> f32 {
        let v = Vec3::new;
        let g = -bones::ANKLE;
        let mut d = f32::MAX;
        for k in 0..5 {
            let t = k as f32 / 4.0;
            let (y, z) = (g + 0.0835 + 0.0335 * t.powf(0.95), -0.1000 + 0.0520 * t);
            let w = 0.0185 - 0.002 * t;
            // Arched over the tongue, crossing a little.
            let tilt = 0.0040 * if k % 2 == 0 { 1.0 } else { -1.0 };
            let (a, m, b) = (v(0.002 - w, y - 0.0035, z + tilt), v(0.002, y + 0.0075, z), v(0.002 + w, y - 0.0035, z - tilt));
            d = d.min(melt(limb(q, a, m, 0.0026, 0.0029), limb(q, m, b, 0.0029, 0.0026), 0.003));
        }
        // A knot and its loops.
        let k = v(0.002, g + 0.1265, -0.0470);
        d = d.min(egg(q, k, v(0.0060, 0.0045, 0.0050)));
        for s in [-1.0f32, 1.0] {
            d = d.min(limb(q, k, k + v(s * 0.0170, -0.0060, -0.0070), 0.0024, 0.0034));
        }
        d
    }

    /// Hair, short and swept, where it shows under the hood.
    pub fn hair(&self, p: Vec3) -> f32 {
        // Strands run up and back from the brow.
        let way = p.x * 0.80 - (p.y - 1.74) * 0.75 + (p.z + 0.02) * 0.35;
        let strands = (way * 520.0 + noise(p * 34.0) * 5.0).sin() * 0.0011 + noise(Vec3::new(way * 260.0, p.y * 30.0, p.z * 30.0)) * 0.0016;
        let line = 1.7300 + p.x * 0.17 - (p.x.abs() * 11.0).powi(2) * 0.010 + noise(Vec3::new(p.x * 62.0, 0.0, 4.0)) * 0.0090 + noise(Vec3::new(p.x * 170.0, 0.0, 9.0)) * 0.0040;
        let thick = 0.0050 + 0.0070 * step(0.0, 0.030, p.y - line);
        both(self.head(p) - thick - strands, line - p.y, 0.005)
    }

    pub fn sock(q: Vec3) -> f32 {
        let g = -bones::ANKLE;
        both(limb(q, Vec3::new(0.0, g + 0.070, 0.002), Vec3::new(0.0, g + 0.190, 0.004), 0.0305, 0.0360) - (q.y * TAU / 0.0052).sin() * 0.0004, (g + 0.060 - q.y).max(q.y - g - 0.180), 0.004)
    }

    // --- gloves ---------------------------------------------------------------------------

    /// Over the hand and the first bones of the fingers, or over all of them.
    pub fn glove(q: Vec3, whole: bool) -> f32 {
        let mut d = Self::hand(q) - 0.0014;
        // Seams between the fingers' backs, a crease across the palm, the edge of the cuff.
        d += 0.0009 * (-((q.y - 0.030) / 0.0022).powi(2)).exp() * step(0.0, 0.006, q.z);
        d -= noise(q * 120.0) * 0.00022;
        d = both(d, -0.034 - q.y, 0.002);
        if whole {
            return d;
        }
        // Cut off half way down each finger, with a hem.
        let mut out = -1.0f32;
        for f in 0..4 {
            let (far, along) = Self::finger(q, f);
            if far < 0.0065 {
                let l = along - 0.80;
                out = out.max(l * 0.036);
                d -= 0.0008 * near(l, -0.05, 0.07);
            }
        }
        let v = Vec3::new;
        let t = (q - v(-0.0445, 0.060, -0.022)).dot((v(-0.0530, 0.086, -0.036) - v(-0.0445, 0.060, -0.022)).normalize());
        if Self::thumb(q) < 0.0045 && q.x < -0.030 {
            out = out.max(t - 0.014);
        }
        both(d, out, 0.0012)
    }

    /// The strap that closes a glove at the wrist.
    pub fn strap(q: Vec3) -> f32 {
        let d = limb(q, Vec3::new(0.0, -0.045, 0.001), Vec3::new(0.0, 0.012, 0.001), 0.0262, 0.0235).max(q.z.abs() - 0.0205);
        both(both(d - 0.0042, 0.0004 - d, 0.001), (q.y + 0.005 + q.x * 0.10).abs() - 0.0080, 0.0018)
    }

    /// A thin plate over the knuckles and one on the back of the hand.
    pub fn guard(q: Vec3) -> f32 {
        let d = Self::hand(q);
        let sheet = both(d - 0.0044, -0.0010 - d, 0.001);
        let bar = slab(q, Vec3::new(-0.001, 0.0845 + 0.004 * near(q.x, -0.008, 0.03), 0.012), Vec3::new(0.0345, 0.0080, 0.0140), 0.006);
        let back = slab(q, Vec3::new(0.002, 0.052, 0.014), Vec3::new(0.0210, 0.0165, 0.0120), 0.007);
        both(sheet, bar.min(back), 0.0022).max(0.002 - q.z)
    }

    /// Rubber where a hand takes hold.
    pub fn grip(q: Vec3) -> f32 {
        let d = Self::hand(q);
        let sheet = both(d - 0.0040, -0.0010 - d, 0.001);
        let across = slab(q, Vec3::new(0.000, 0.0800, -0.014), Vec3::new(0.0330, 0.0095, 0.0120), 0.006);
        let heel = slab(q, Vec3::new(0.0235, 0.0370, -0.016), Vec3::new(0.0120, 0.0240, 0.0130), 0.008);
        let ball = slab(q, Vec3::new(-0.0235, 0.0290, -0.020), Vec3::new(0.0110, 0.0190, 0.0130), 0.008);
        both(sheet, across.min(heel).min(ball), 0.0018).max(q.z - 0.001)
    }

    // --- sewn and screwed on ------------------------------------------------------------------

    /// Half way across a strap of the pack at this height, from the middle of the chest.
    fn strap_line(y: f32) -> f32 {
        0.104 + 0.030 * step(1.36, 1.14, y) + 0.056 * step(1.380, 1.475, y)
    }

    /// Hard parts of the harness: the clip on the chest, sliders on both straps, and loops
    /// of webbing to hang something from.
    pub fn buckle(&self, p: Vec3) -> f32 {
        let d = self.outside(p);
        let sheet = |low: f32, high: f32| both(d - high, low - d, 0.0012);
        let flat_ = |c: Vec2, h: Vec2, r: f32| slab(Vec3::new(p.x, p.y, 0.0), c.extend(0.0), h.extend(1.0), r);
        // The clip: a body, two prongs one can see through its windows, a ridge to press.
        let c = Vec2::new(Self::zip_line(1.300), 1.300);
        let mut clip = both(sheet(0.0035, 0.0102), flat_(c, Vec2::new(0.0225, 0.0128), 0.0050), 0.0016);
        for s in [-1.0f32, 1.0] {
            clip = carve(clip, flat_(c + Vec2::new(s * 0.0125, 0.0), Vec2::new(0.0030, 0.0066), 0.0012).max(0.0072 - d), 0.0010);
        }
        clip = melt(clip, both(sheet(0.008, 0.0118), flat_(c, Vec2::new(0.0052, 0.0088), 0.0024), 0.0012), 0.0014);
        let m = Vec3::new(p.x.abs(), p.y, p.z);
        let mut rest = f32::MAX;
        for y in [1.405f32, 1.205] {
            let at = Vec2::new(Self::strap_line(y), y);
            let q = Vec3::new(m.x, m.y, 0.0);
            let frame = slab(q, at.extend(0.0), Vec3::new(0.0245, 0.0098, 1.0), 0.0030);
            let hole = slab(q, at.extend(0.0) + Vec3::Y * 0.0048, Vec3::new(0.0195, 0.0020, 1.0), 0.0008).min(slab(q, at.extend(0.0) - Vec3::Y * 0.0048, Vec3::new(0.0195, 0.0020, 1.0), 0.0008));
            rest = rest.min(carve(both(sheet(0.0060, 0.0118), frame, 0.0014), hole, 0.0008));
        }
        for y in [1.345f32, 1.318, 1.262, 1.235] {
            let at = Vec2::new(Self::strap_line(y), y);
            let band = slab(Vec3::new(m.x, m.y, 0.0), at.extend(0.0), Vec3::new(0.0200, 0.0058, 1.0), 0.0010);
            // Sewn down at three places, standing off between them.
            let off = 0.0014 * ((m.x - at.x) * TAU / 0.0195).cos().abs();
            rest = rest.min(both(both(d - 0.0104 - off, 0.0074 - d, 0.0008), band, 0.0008));
        }
        clip.min(rest).max(p.z + 0.02)
    }

    /// Down onto a cloth from outside of it, along `way`.
    fn settle(f: Field, mut p: Vec3, way: Vec3) -> Option<(Vec3, Vec3)> {
        for _ in 0..34 {
            let d = f(p);
            if d.abs() < 0.0002 {
                return Some((p, slope(f, p, 0.002).normalize_or(-way)));
            }
            p += way * d.clamp(-0.02, 0.03) * 0.85;
        }
        None
    }

    /// Every seam that is sewn with a thread one can see: where it runs, on which cloth, and
    /// the colour of the thread.
    fn sewn(&self) -> Vec<(Vec<(Vec3, Vec3)>, Vec3)> {
        let v = Vec3::new;
        let (coat, legs) = (|p: Vec3| self.jacket(p), |p: Vec3| self.trousers(p));
        let (pale, dark, loud) = (v(0.56, 0.54, 0.50), v(0.20, 0.215, 0.24), v(0.62, 0.20, 0.055));
        let mut out: Vec<(Vec<(Vec3, Vec3)>, Vec3)> = vec![];
        let run = |n: usize, f: Field, at: &dyn Fn(f32) -> (Vec3, Vec3)| (0..=n).filter_map(|k| { let (p, way) = at(k as f32 / n as f32); Self::settle(f, p, way) }).collect::<Vec<_>>();
        for s in [-1.0f32, 1.0] {
            // Either side of the front zip.
            out.push((run(60, &coat, &|t| { let y = 0.935 + 0.565 * t; (v(Self::zip_line(y) + s * 0.0150, y, -0.24), Vec3::Z) }), dark));
            // Round the pockets, close beside their zips.
            for side in [-1.0f32, 1.0] {
                out.push((run(14, &coat, &|t| (v(s * (0.128 - 0.028 * t) + side * 0.0100, 1.066 - 0.110 * t, -0.24), Vec3::Z)), pale));
            }
            // Down the outside of both legs, twice, and all round the cargo pockets.
            let b = pick(s > 0.0, Bone::ThighL, Bone::ThighR);
            let rest = bones::rest()[b as usize];
            let on = |y: f32, z: f32| (rest.transform_point3(v(s * 0.170, y, z)), rest.transform_vector3(v(-s, 0.0, 0.0)));
            for z in [-0.0035f32, 0.0115] {
                out.push((run(40, &legs, &|t| on(-0.060 - 0.070 * t, z)), dark));
                out.push((run(30, &legs, &|t| on(-0.302 - 0.180 * t, z)), dark));
            }
            let (top, low, wide) = (-0.146, -0.284, 0.051);
            out.push((run(20, &legs, &|t| on(low, 0.004 - wide + 2.0 * wide * t)), pale * 0.62));
            out.push((run(20, &legs, &|t| on(top - 0.028, 0.004 - wide + 2.0 * wide * t)), loud));
            for side in [-1.0f32, 1.0] {
                out.push((run(26, &legs, &|t| on(top - 0.034 + (low - top + 0.034) * t, 0.004 + side * wide)), pale * 0.62));
            }
        }
        // Along the yoke, below the piping, in front and behind; and round the hem.
        for z in [-1.0f32, 1.0] {
            out.push((run(56, &coat, &|t| { let x = -0.138 + 0.276 * t; let y = if z < 0.0 { 1.372 - (x.abs() - 0.02).max(0.0) * 0.20 } else { 1.392 - x.abs() * 0.12 }; (v(x, y - 0.0105, z * 0.24), v(0.0, 0.0, -z)) }), pale));
        }
        for y in [0.934f32, 0.9405] {
            out.push((run(190, &coat, &|t| { let a = t * TAU; let way = v(a.sin(), 0.0, a.cos()); (v(0.0, y, 0.01) + way * 0.27, -way) }), pale));
        }
        out
    }

    /// The threads themselves, stitch by stitch, and a woven label on the chest.
    fn threads(&self) -> Skin {
        let mut s = Skin::default();
        let mut put = |c: Vec3, along: Vec3, up: Vec3, h: Vec3, color: Vec3| {
            let side = along.cross(up).normalize_or(Vec3::X);
            let first = s.pos.len() as u32;
            for k in 0..8 {
                let g = Vec3::new(if k & 1 == 0 { -1.0 } else { 1.0 }, if k & 2 == 0 { -1.0 } else { 1.0 }, if k & 4 == 0 { -1.0 } else { 1.0 });
                // Narrower on top, as a thread is round.
                let slim = if g.y > 0.0 { 0.62 } else { 1.0 };
                s.pos.push(c + along * g.x * h.x * (if g.y > 0.0 { 0.80 } else { 1.0 }) + up * g.y * h.y + side * g.z * h.z * slim);
                s.nor.push((along * g.x * 0.35 + up * (0.55 + 0.45 * g.y) + side * g.z * 0.8).normalize_or(up));
                s.color.push([color.x, color.y, color.z, 1.0]);
            }
            const FACES: [[u32; 4]; 6] = [[0, 1, 3, 2], [4, 6, 7, 5], [0, 4, 5, 1], [2, 3, 7, 6], [0, 2, 6, 4], [1, 5, 7, 3]];
            let out = along.cross(up).dot(side) > 0.0;
            for f in FACES {
                for t in [[f[0], f[1], f[2]], [f[0], f[2], f[3]]] {
                    s.idx.extend(if out { [t[0], t[2], t[1]] } else { t }.map(|i| first + i));
                }
            }
        };
        for (line, color) in self.sewn() {
            // Evenly, however the line was found.
            let mut left = 0.0;
            for w in line.windows(2) {
                let ((p, n), (q, _)) = (w[0], w[1]);
                let long = p.distance(q);
                if long > 0.05 || long < 1e-5 {
                    continue;
                }
                let way = (q - p) / long;
                let mut t = left;
                while t < long {
                    put(p + way * t + n * 0.0003, way, n, Vec3::new(0.0018, 0.00055, 0.00050), color * (0.88 + 0.24 * hash((t * 9e4) as i32, (p.x * 9e3) as i32, (p.y * 9e3) as i32)));
                    t += 0.0050;
                }
                left = t - long;
            }
        }
        // The label: a bar of silver, one of colour, sewn on over the heart.
        let coat = |p: Vec3| self.jacket(p);
        for (k, (x, w, color)) in [(-0.0885f32, 0.0200f32, Vec3::new(0.60, 0.61, 0.62)), (-0.0610, 0.0062, Vec3::new(0.62, 0.20, 0.055))].into_iter().enumerate() {
            for i in 0..4 {
                let u = x + w * (i as f32 - 1.5) * 0.5;
                if let Some((p, n)) = Self::settle(&coat, Vec3::new(u, 1.318, -0.24), Vec3::Z) {
                    let along = (Vec3::X - n * n.x).normalize_or(Vec3::X);
                    put(p + n * 0.0004, along, n, Vec3::new(w * 0.255 / 0.80, 0.0007, 0.0100 / 0.62 * 0.8), color * (1.0 - 0.06 * k as f32));
                }
            }
        }
        s
    }

    // --- everything near ----------------------------------------------------------------------

    /// Whatever is there at rest, to see what keeps the light off a place.
    pub fn all(&self, p: Vec3) -> f32 {
        let mut d = self.jacket(p).min(self.trousers(p));
        if p.y > 1.45 {
            d = d.min(self.gaiter(p)).min(self.head(p));
        }
        d
    }
}

// --- nets --------------------------------------------------------------------------------

/// A garment, tied to the bones.
#[derive(Clone, Default)]
pub struct Skin {
    pub pos: Vec<Vec3>,
    pub nor: Vec<Vec3>,
    pub tan: Vec<Vec4>,
    pub uv: Vec<Vec2>,
    pub color: Vec<[f32; 4]>,
    pub bones: Vec<[u16; 4]>,
    pub weights: Vec<[f32; 4]>,
    pub idx: Vec<u32>,
}

/// A stiff part of a garment in the frame of its bone: three corners to a triangle, and its
/// colour all in all.
pub struct Piece {
    pub bone: Bone,
    pub pos: Vec<Vec3>,
    pub nor: Vec<Vec3>,
    pub tone: Vec3,
}

pub type Field<'a> = &'a (dyn Fn(Vec3) -> f32 + Sync);

fn slope(f: Field, p: Vec3, e: f32) -> Vec3 {
    // Four corners of a tetrahedron are enough.
    let k = [Vec3::new(1.0, -1.0, -1.0), Vec3::new(-1.0, -1.0, 1.0), Vec3::new(-1.0, 1.0, -1.0), Vec3::new(1.0, 1.0, 1.0)];
    k.iter().map(|k| *k * f(p + *k * e)).sum::<Vec3>() / (4.0 * e)
}

/// Lay a net of about this mesh width over whatever is below zero in the box, and pull it
/// tight.
pub fn net(f: Field, lo: Vec3, hi: Vec3, cell: f32) -> Skin {
    const B: usize = 4;
    let n = ((hi - lo) / cell).ceil().as_uvec3() + 1;
    let (nx, ny, nz) = (n.x as usize, n.y as usize, n.z as usize);
    let at = |i: usize, j: usize, k: usize| lo + Vec3::new(i as f32, j as f32, k as f32) * cell;
    let mut d = vec![1.0f32; nx * ny * nz];
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let layer = nx * ny;
    let next = std::sync::atomic::AtomicUsize::new(0);
    // Blocks far from the surface are filled in one go.
    let chunks: Vec<std::sync::Mutex<&mut [f32]>> = d.chunks_mut(layer * B).map(std::sync::Mutex::new).collect();
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| loop {
                let c = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(slot) = chunks.get(c) else { break };
                let mut out = slot.lock().expect("nobody panics");
                let deep = out.len() / layer;
                for bj in (0..ny).step_by(B) {
                    for bi in (0..nx).step_by(B) {
                        let mid = at(bi, bj, c * B) + Vec3::splat((B as f32 - 1.0) * 0.5 * cell);
                        let m = f(mid);
                        let skip = m.abs() > cell * B as f32 * 1.9 + 0.012;
                        for k in 0..deep {
                            for j in bj..(bj + B).min(ny) {
                                for i in bi..(bi + B).min(nx) {
                                    out[k * layer + j * nx + i] = if skip { m } else { f(at(i, j, c * B + k)) };
                                }
                            }
                        }
                    }
                }
            });
        }
    });
    drop(chunks);
    // One knot in every cell the surface passes through.
    let id = |i: usize, j: usize, k: usize| k * layer + j * nx + i;
    let mut knot = vec![u32::MAX; d.len()];
    let mut pos: Vec<Vec3> = Vec::new();
    for k in 0..nz - 1 {
        for j in 0..ny - 1 {
            for i in 0..nx - 1 {
                let c = |a: usize| d[id(i + (a & 1), j + (a >> 1 & 1), k + (a >> 2))];
                let mask = (0..8).fold(0, |m, a| m | ((c(a) < 0.0) as u32) << a);
                if mask == 0 || mask == 255 {
                    continue;
                }
                let (mut sum, mut count) = (Vec3::ZERO, 0.0);
                for a in 0..8usize {
                    for bit in [1usize, 2, 4] {
                        let b = a | bit;
                        if b != a && (c(a) < 0.0) != (c(b) < 0.0) {
                            let t = c(a) / (c(a) - c(b));
                            let v = |a: usize| Vec3::new((a & 1) as f32, (a >> 1 & 1) as f32, (a >> 2) as f32);
                            sum += v(a).lerp(v(b), t);
                            count += 1.0;
                        }
                    }
                }
                knot[id(i, j, k)] = pos.len() as u32;
                pos.push(at(i, j, k) + sum / count * cell);
            }
        }
    }
    let mut idx = Vec::with_capacity(pos.len() * 6);
    for k in 1..nz - 1 {
        for j in 1..ny - 1 {
            for i in 1..nx - 1 {
                let here = d[id(i, j, k)] < 0.0;
                for (axis, o) in [(0, (1, 0, 0)), (1, (0, 1, 0)), (2, (0, 0, 1))] {
                    let there = d[id(i + o.0, j + o.1, k + o.2)] < 0.0;
                    if here == there {
                        continue;
                    }
                    let q = match axis {
                        0 => [id(i, j - 1, k - 1), id(i, j, k - 1), id(i, j, k), id(i, j - 1, k)],
                        1 => [id(i - 1, j, k - 1), id(i - 1, j, k), id(i, j, k), id(i, j, k - 1)],
                        _ => [id(i - 1, j - 1, k), id(i, j - 1, k), id(i, j, k), id(i - 1, j, k)],
                    }
                    .map(|c| knot[c]);
                    let q = if here { q } else { [q[3], q[2], q[1], q[0]] };
                    // Cut along the shorter way.
                    let p = |a: usize| pos[q[a] as usize];
                    if p(0).distance_squared(p(2)) <= p(1).distance_squared(p(3)) {
                        idx.extend([q[0], q[1], q[2], q[0], q[2], q[3]]);
                    } else {
                        idx.extend([q[0], q[1], q[3], q[1], q[2], q[3]]);
                    }
                }
            }
        }
    }
    // Pull tight, and ask the surface itself which way it faces.
    let mut nor = vec![Vec3::Y; pos.len()];
    let size = pos.len().div_ceil(threads).max(1);
    std::thread::scope(|s| {
        for (p, n) in pos.chunks_mut(size).zip(nor.chunks_mut(size)) {
            s.spawn(move || {
                for (p, n) in p.iter_mut().zip(n) {
                    let from = *p;
                    for _ in 0..3 {
                        let g = slope(f, *p, 0.0006);
                        let step = g * f(*p) / g.length_squared().max(0.05);
                        *p -= step.clamp_length_max(cell * 0.4);
                    }
                    *p = from + (*p - from).clamp_length_max(cell * 0.9);
                    *n = slope(f, *p, (cell * 0.22).max(0.0007)).normalize_or(Vec3::Y);
                }
            });
        }
    });
    Skin { pos, nor, idx, ..Default::default() }
}

impl Skin {
    /// Colours: `paint` for every place, darker where `around` keeps the light off.
    pub fn painted(mut self, around: Field, paint: impl Fn(Vec3, Vec3) -> Vec3 + Sync) -> Self {
        let n = self.pos.len();
        self.color = vec![[1.0; 4]; n];
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
        let size = n.div_ceil(threads).max(1);
        let paint = &paint;
        std::thread::scope(|s| {
            for ((p, m), c) in self.pos.chunks(size).zip(self.nor.chunks(size)).zip(self.color.chunks_mut(size)) {
                s.spawn(move || {
                    for ((p, n), c) in p.iter().zip(m).zip(c) {
                        let (mut shade, mut w) = (0.0, 1.0);
                        for k in 1..=4 {
                            let h = 0.004 + 0.0125 * k as f32;
                            shade += (h - around(*p + *n * h)).max(0.0) * w;
                            w *= 0.72;
                        }
                        let light = (1.0 - shade * 7.5).clamp(0.22, 1.0);
                        let v = paint(*p, *n) * light;
                        *c = [v.x, v.y, v.z, 1.0];
                    }
                });
            }
        });
        self
    }

    /// Two cloths in one skin: below zero of `where_` everything is dyed. The net is cut
    /// along the line between them, so that the seam is as sharp as if it were sewn.
    pub fn dyed(mut self, where_: Field, dye: Vec3) -> Self {
        let side: Vec<f32> = self.pos.iter().map(|p| where_(*p)).collect();
        let color = |c: [f32; 4], on: bool| if on { [c[0] * dye.x, c[1] * dye.y, c[2] * dye.z, c[3]] } else { c };
        let mut cut: std::collections::HashMap<(u32, u32), [u32; 2]> = std::collections::HashMap::new();
        let mut idx = Vec::with_capacity(self.idx.len() + self.idx.len() / 8);
        for t in 0..self.idx.len() / 3 {
            let tri = [self.idx[t * 3], self.idx[t * 3 + 1], self.idx[t * 3 + 2]];
            let on = tri.map(|i| side[i as usize] < 0.0);
            let Some(alone) = (0..3).find(|k| on[*k] != on[(k + 1) % 3] && on[*k] != on[(k + 2) % 3]) else {
                idx.extend(tri);
                continue;
            };
            let [a, b, c] = [tri[alone], tri[(alone + 1) % 3], tri[(alone + 2) % 3]];
            // Where the line crosses an edge there are two knots, one of each cloth.
            let mut at = |a: u32, b: u32| {
                *cut.entry((a.min(b), a.max(b))).or_insert_with(|| {
                    let (i, k) = (a.min(b) as usize, a.max(b) as usize);
                    let t = (side[i] / (side[i] - side[k])).clamp(0.0, 1.0);
                    let (p, n) = (self.pos[i].lerp(self.pos[k], t), self.nor[i].lerp(self.nor[k], t).normalize_or(self.nor[i]));
                    let shade: [f32; 4] = std::array::from_fn(|c| self.color[i][c] + (self.color[k][c] - self.color[i][c]) * t);
                    let first = self.pos.len() as u32;
                    for on in [false, true] {
                        self.pos.push(p);
                        self.nor.push(n);
                        self.color.push(color(shade, on));
                    }
                    [first, first + 1]
                })
            };
            let (p, q) = (at(a, b), at(a, c));
            let (own, other) = (on[alone] as usize, !on[alone] as usize);
            idx.extend([a, p[own], q[own], p[other], b, c, p[other], c, q[other]]);
        }
        for (c, s) in self.color.iter_mut().zip(&side) {
            *c = color(*c, *s < 0.0);
        }
        self.idx = idx;
        self
    }

    /// Drawn in by this much, and with nothing but its shape: what it throws a shadow with.
    pub fn shrunk(mut self, by: f32) -> Self {
        self.pos.iter_mut().zip(&self.nor).for_each(|(p, n)| *p -= *n * by);
        self
    }

    /// Tie every knot to at most four bones.
    pub fn tied(mut self, to: impl Fn(Vec3) -> Vec<(Bone, f32)>) -> Self {
        for p in &self.pos {
            let mut w: Vec<(Bone, f32)> = to(*p).into_iter().filter(|w| w.1 > 1e-3).collect();
            w.sort_by(|a, b| b.1.total_cmp(&a.1));
            w.truncate(4);
            let sum: f32 = w.iter().map(|w| w.1).sum::<f32>().max(1e-6);
            let get = |i: usize| w.get(i).map_or((0, 0.0), |w| (w.0 as u16, w.1 / sum));
            let four = [get(0), get(1), get(2), get(3)];
            self.bones.push(four.map(|f| f.0));
            self.weights.push(four.map(|f| f.1));
        }
        self
    }

    /// Thread directions for the weave: `wrap` says for a place which limb it belongs to, the
    /// angle round it in turns, how many tiles go round, and how far along it is in tiles.
    /// Where a limb's turn is complete, knots are doubled.
    pub fn woven(mut self, wrap: impl Fn(Vec3) -> (u8, f32, f32, f32)) -> Self {
        let raw: Vec<(u8, f32, f32, f32)> = self.pos.iter().map(|p| wrap(*p)).collect();
        self.uv = raw.iter().map(|r| Vec2::new(r.1 * r.2, r.3)).collect();
        let mut made: std::collections::HashMap<(u32, u8, i8), u32> = std::collections::HashMap::new();
        for t in 0..self.idx.len() / 3 {
            let tri = [self.idx[t * 3], self.idx[t * 3 + 1], self.idx[t * 3 + 2]];
            // The limb that most of it is on.
            let l = tri.map(|i| raw[i as usize].0);
            let own = if l[0] == l[1] || l[0] == l[2] { l[0] } else { l[1] };
            let lead = tri.into_iter().find(|i| raw[*i as usize].0 == own).unwrap_or(tri[0]);
            let base = raw[lead as usize].1;
            for (c, i) in tri.into_iter().enumerate() {
                let r = raw[i as usize];
                let turn = if r.1 - base > 0.5 { -1i8 } else if r.1 - base < -0.5 { 1 } else { 0 };
                if turn == 0 && r.0 == own {
                    continue;
                }
                let j = *made.entry((i, own, turn)).or_insert_with(|| {
                    let k = i as usize;
                    self.pos.push(self.pos[k]);
                    self.nor.push(self.nor[k]);
                    if !self.color.is_empty() {
                        self.color.push(self.color[k]);
                    }
                    if !self.bones.is_empty() {
                        self.bones.push(self.bones[k]);
                        self.weights.push(self.weights[k]);
                    }
                    self.uv.push(Vec2::new((r.1 + turn as f32) * r.2, r.3));
                    (self.pos.len() - 1) as u32
                });
                self.idx[t * 3 + c] = j;
            }
        }
        // Which way the threads run, for the light to catch.
        let mut tan = vec![Vec3::ZERO; self.pos.len()];
        for t in self.idx.chunks(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| i as usize);
            let (e, f) = (self.pos[b] - self.pos[a], self.pos[c] - self.pos[a]);
            let (u, v) = (self.uv[b] - self.uv[a], self.uv[c] - self.uv[a]);
            let det = u.x * v.y - v.x * u.y;
            if det.abs() > 1e-10 {
                let k = ((e * v.y - f * u.y) * det.signum()).normalize_or_zero();
                [a, b, c].iter().for_each(|i| tan[*i] += k);
            }
        }
        self.tan = tan.iter().zip(&self.nor).map(|(t, n)| (*t - *n * t.dot(*n)).try_normalize().unwrap_or_else(|| n.any_orthonormal_vector()).extend(1.0)).collect();
        self
    }

    /// The same for the other side of the body: across the middle, left for right.
    pub fn mirrored(&self) -> Self {
        let mut m = self.clone();
        let flip = |v: &mut Vec3| v.x = -v.x;
        m.pos.iter_mut().for_each(flip);
        m.nor.iter_mut().for_each(flip);
        m.tan.iter_mut().for_each(|t| (t.x, t.w) = (-t.x, -t.w));
        m.idx.chunks_mut(3).for_each(|t| t.swap(1, 2));
        for b in m.bones.iter_mut().flatten() {
            // Pairs follow each other, left first.
            if *b >= 5 {
                *b = if (*b - 5).is_multiple_of(2) { *b + 1 } else { *b - 1 };
            }
        }
        m
    }

    /// Moved into another frame, turned but not stretched.
    pub fn moved(mut self, m: Mat4) -> Self {
        self.pos.iter_mut().for_each(|p| *p = m.transform_point3(*p));
        self.nor.iter_mut().for_each(|n| *n = m.transform_vector3(*n).normalize());
        self.tan.iter_mut().for_each(|t| *t = m.transform_vector3(t.truncate()).normalize().extend(t.w));
        self
    }

    /// Both as one.
    pub fn with(mut self, o: &Self) -> Self {
        let n = self.pos.len() as u32;
        self.pos.extend(&o.pos);
        self.nor.extend(&o.nor);
        self.tan.extend(&o.tan);
        self.uv.extend(&o.uv);
        self.color.extend(&o.color);
        self.bones.extend(&o.bones);
        self.weights.extend(&o.weights);
        self.idx.extend(o.idx.iter().map(|i| i + n));
        self
    }

    /// Cut up into stiff pieces, one for each bone that leads somewhere, in the bones' own
    /// frames: for whoever cannot bend a mesh. Light and dark cloth are kept apart.
    pub fn pieces(&self) -> Vec<Piece> {
        let rest = bones::rest();
        let mut out = std::collections::BTreeMap::<(usize, bool), (Piece, f32)>::new();
        for t in self.idx.chunks(3) {
            let mut share = std::collections::BTreeMap::<usize, f32>::new();
            let mut tone = Vec3::ZERO;
            for i in t {
                let i = *i as usize;
                tone += Vec3::new(self.color[i][0], self.color[i][1], self.color[i][2]) / 3.0;
                for k in 0..4 {
                    let b = bones::ALL[self.bones[i][k] as usize];
                    // Helpers go with the joint they help.
                    *share.entry(b.half_of().unwrap_or(b) as usize).or_default() += self.weights[i][k];
                }
            }
            let bone = share.into_iter().max_by(|a, b| a.1.total_cmp(&b.1)).map_or(0, |b| b.0);
            let (e, count) = out.entry((bone, tone.max_element() < 0.55)).or_insert((Piece { bone: bones::ALL[bone], pos: vec![], nor: vec![], tone: Vec3::ZERO }, 0.0));
            let to = rest[bone].inverse();
            for i in t {
                e.pos.push(to.transform_point3(self.pos[*i as usize]));
                e.nor.push(to.transform_vector3(self.nor[*i as usize]).normalize_or(Vec3::Y));
            }
            e.tone += tone;
            *count += 1.0;
        }
        out.into_values().map(|(p, k)| Piece { tone: p.tone / k, ..p }).collect()
    }
}

// --- ties -------------------------------------------------------------------------------

impl Person {
    /// Shared out between a joint, its helper and the next, `t` metres past the bend.
    fn bend(t: f32, wide: f32) -> [f32; 3] {
        let k = step(-wide, wide, t);
        let half = 1.0 - (2.0 * k - 1.0).abs();
        [(1.0 - 2.0 * k).max(0.0), half, (2.0 * k - 1.0).max(0.0)]
    }

    fn spine(p: Vec3, out: &mut Vec<(Bone, f32)>, share: f32) {
        let a = step(0.965, 1.060, p.y);
        let b = step(1.080, 1.230, p.y);
        let c = step(1.465, 1.535, p.y);
        let d = step(1.545, 1.625, p.y);
        out.extend([(Bone::Hips, share * (1.0 - a)), (Bone::Spine, share * a * (1.0 - b)), (Bone::Chest, share * b * (1.0 - c)), (Bone::Neck, share * c * (1.0 - d)), (Bone::Head, share * d)]);
    }

    /// For the jacket and what is worn on it.
    pub fn tie_coat(&self, p: Vec3) -> Vec<(Bone, f32)> {
        let right = p.x > 0.0;
        let b = |l, r| pick(right, l, r);
        let mut out = Vec::with_capacity(9);
        let q = self.at.local(b(Bone::ArmL, Bone::ArmR), p);
        let t = -q.y;
        // How much of the arm's, rather than the trunk's.
        let (trunk, arm) = (self.trunk(p), self.arm(p, right).min(self.forearm(p, right)));
        let on = step(-0.030, 0.040, trunk - arm) * step(-0.040, 0.055, t);
        let [none, half, whole] = [(1.0 - 2.0 * on).max(0.0), 1.0 - (2.0 * on - 1.0).abs(), (2.0 * on - 1.0).max(0.0)];
        // The top of the shoulder rides on the collarbone.
        let clav = none * step(0.055, 0.140, p.x.abs()) * step(1.300, 1.410, p.y) * step(1.52, 1.47, p.y);
        // The front of the hem gives way to a raised thigh.
        let lap = none * 0.55 * step(1.010, 0.905, p.y) * step(0.030, -0.070, p.z) * step(0.0, 0.050, p.x.abs());
        out.push((b(Bone::HalfHipL, Bone::HalfHipR), lap));
        Self::spine(p, &mut out, none - clav - lap);
        out.push((b(Bone::ClavL, Bone::ClavR), clav));
        out.push((b(Bone::HalfShoulderL, Bone::HalfShoulderR), half));
        let f = self.at.local(b(Bone::ForeL, Bone::ForeR), p);
        let [upper, elbow, fore] = Self::bend((t - bones::UPPER_ARM - f.y) * 0.5, 0.062);
        out.extend([(b(Bone::ArmL, Bone::ArmR), whole * upper), (b(Bone::HalfElbowL, Bone::HalfElbowR), whole * elbow), (b(Bone::ForeL, Bone::ForeR), whole * fore)]);
        out
    }

    /// For the trousers.
    pub fn tie_legs(&self, p: Vec3) -> Vec<(Bone, f32)> {
        let right = p.x > 0.0;
        let b = |l, r| pick(right, l, r);
        let q = self.at.local(b(Bone::ThighL, Bone::ThighR), p);
        let t = -q.y;
        let mut out = Vec::with_capacity(6);
        // In front the bend of the hip is higher than behind.
        let k = step(-0.045, 0.095, t + p.z * 0.35) * step(0.0, 0.070, p.x.abs() + (t - 0.125).max(0.0));
        let [none, half, whole] = [(1.0 - 2.0 * k).max(0.0), 1.0 - (2.0 * k - 1.0).abs(), (2.0 * k - 1.0).max(0.0)];
        let a = step(0.975, 1.050, p.y);
        out.extend([(Bone::Hips, none * (1.0 - a)), (Bone::Spine, none * a), (b(Bone::HalfHipL, Bone::HalfHipR), half)]);
        let s = self.at.local(b(Bone::ShinL, Bone::ShinR), p);
        let [upper, knee, shin] = Self::bend((t - bones::THIGH - s.y) * 0.5, 0.070);
        out.extend([(b(Bone::ThighL, Bone::ThighR), whole * upper), (b(Bone::HalfKneeL, Bone::HalfKneeR), whole * knee), (b(Bone::ShinL, Bone::ShinR), whole * shin)]);
        out
    }

    pub fn tie_head(p: Vec3) -> Vec<(Bone, f32)> {
        let mut out = Vec::with_capacity(5);
        Self::spine(p, &mut out, 1.0);
        out
    }

    /// For shoes, given in the frame of a right foot.
    pub fn tie_shoe(q: Vec3) -> Vec<(Bone, f32)> {
        let k = step(-0.100, -0.160, q.z);
        let up = step(0.030, 0.075, q.y);
        vec![(Bone::FootR, (1.0 - k) * (1.0 - up)), (Bone::ToesR, k), (Bone::ShinR, (1.0 - k) * up)]
    }

    /// For a right hand and its glove, in its own frame.
    pub fn tie_hand(q: Vec3) -> Vec<(Bone, f32)> {
        let thumb = step(0.0060, -0.0060, Self::thumb(q) - Self::fingers(q).min(slab(q, Vec3::new(0.004, 0.046, 0.0), Vec3::new(0.0335, 0.048, 0.0128), 0.0125))) * step(0.020, 0.046, q.y);
        let mut near = (f32::MAX, 0.0, 0);
        for f in 0..4 {
            let (d, t) = Self::finger(q, f);
            if d < near.0 {
                near = (d, t, f);
            }
        }
        let first = step(0.074, 0.098, q.y) * (1.0 - thumb);
        let tips = first * step(0.80, 1.22, near.1);
        vec![(Bone::HandR, 1.0 - thumb - first), (Bone::FingR, first - tips), (Bone::TipsR, tips), (Bone::ThumbR, thumb)]
    }

    // --- threads --------------------------------------------------------------------------

    /// How the weave of a tile this size runs over the jacket.
    pub fn weave_coat(&self, p: Vec3, tile: f32) -> (u8, f32, f32, f32) {
        let right = p.x > 0.0;
        let arm = self.at.local(pick(right, Bone::ArmL, Bone::ArmR), p);
        let on = self.trunk(p) - self.arm(p, right).min(self.forearm(p, right));
        if on > 0.004 && -arm.y > 0.0 {
            let turn = arm.z.atan2(arm.x) / TAU + 0.5;
            return (1 + right as u8, turn, (TAU * 0.048 / tile).round(), -arm.y / tile);
        }
        let round = if p.y > 1.5 { 0.098 } else { 0.150 };
        (if p.y > 1.5 { 3 } else { 0 }, p.x.atan2(p.z) / TAU + 0.5, (TAU * round / tile).round(), p.y / tile)
    }

    pub fn weave_legs(&self, p: Vec3, tile: f32) -> (u8, f32, f32, f32) {
        let right = p.x > 0.0;
        let q = self.at.local(pick(right, Bone::ThighL, Bone::ThighR), p);
        if q.y < 0.010 {
            return (1 + right as u8, q.z.atan2(q.x) / TAU + 0.5, (TAU * 0.070 / tile).round(), -q.y / tile);
        }
        (0, p.x.atan2(p.z) / TAU + 0.5, (TAU * 0.145 / tile).round(), p.y / tile)
    }
}

/// The parts of a runner.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Part {
    Jacket,
    Vest,
    Zip,
    Cords,
    Trousers,
    Face,
    Hair,
    Gaiter,
    Lens,
    Frame,
    Sling,
    Pouch,
    /// Of whatever is worn on the back, and what holds it together.
    Straps,
    Buckle,
    /// What everything is sewn with.
    Thread,
    Upper,
    Midsole,
    Outsole,
    Laces,
    Sock,
    Hand,
    HalfGlove,
    Glove,
    Strap,
    Guard,
    Grip,
    /// Of the own arm, in the frame of the hand.
    Sleeve,
}

pub const PARTS: [Part; 27] = [
    Part::Jacket, Part::Vest, Part::Zip, Part::Cords, Part::Trousers, Part::Face, Part::Hair, Part::Gaiter, Part::Lens, Part::Frame, Part::Sling, Part::Pouch, Part::Straps, Part::Buckle, Part::Thread, Part::Upper, Part::Midsole, Part::Outsole, Part::Laces, Part::Sock, Part::Hand, Part::HalfGlove, Part::Glove, Part::Strap, Part::Guard, Part::Grip, Part::Sleeve,
];

/// The second cloth of the jacket, as a share of the first.
const SLATE: Vec3 = Vec3::new(0.270, 0.330, 0.430);

/// Size of a tile of the cloth, metres.
pub const TILE: f32 = 0.24;

impl Part {
    /// Worn on both sides.
    pub fn paired(self) -> bool {
        matches!(self, Part::Upper | Part::Midsole | Part::Outsole | Part::Laces | Part::Sock) || self.on_hand()
    }

    pub fn on_hand(self) -> bool {
        matches!(self, Part::Hand | Part::HalfGlove | Part::Glove | Part::Strap | Part::Guard | Part::Grip)
    }

    /// Made as a net `coarse` times as wide as the finest one. Shoes and hands come as the
    /// right one, in the frames of foot and hand.
    pub fn make(self, who: &Person, coarse: f32) -> Skin {
        let v = Vec3::new;
        let around = |p: Vec3| who.all(p);
        let one = Vec3::ONE;
        // Cloth lightens where it rubs and is never one even tone.
        let worn = |p: Vec3| 1.0 + noise(p * 5.0) * 0.075 + noise(p * 23.0) * 0.045;
        // Elbows and knees are rubbed pale, hems and cuffs have picked up the city.
        let rubbed = |b: [Bone; 2], p: Vec3, r: f32| { let q = who.at.local(pick(p.x > 0.0, b[0], b[1]), p); (1.0 - (q / Vec3::new(1.0, 1.25, 1.0)).length() / r).clamp(0.0, 1.0) };
        let foot = |q: Vec3| Person::upper(q).min(Person::midsole(q));
        let hand = |q: Vec3| Person::hand(q);
        let round = |p: Vec3| (0u8, p.x.atan2(p.z) / TAU + 0.5, 2.0, p.y / TILE);
        let lying = |q: Vec3| (0u8, q.x.atan2(q.y + 0.045) / TAU + 0.5, 2.0, q.z / TILE);
        let (foot_lo, foot_hi) = (v(-0.064, -0.092, -0.232), v(0.064, 0.055, 0.084));
        let (hand_lo, hand_hi) = (v(-0.078, -0.084, -0.082), v(0.056, 0.205, 0.034));
        match self {
            Part::Jacket => net(&|p| who.jacket(p), v(-0.62, 0.868, -0.215), v(0.62, 1.860, 0.215), 0.0056 * coarse)
                .painted(&around, |p, n| {
                    // The inside of the hood is in another cloth, and dark.
                    let c = v(0.0, p.y.clamp(1.50, 1.70), 0.012);
                    let inside = p.y > 1.48 && n.dot(p - c) < -0.006 && (p - c).length() < 0.16;
                    let elbow = rubbed([Bone::ForeL, Bone::ForeR], p, 0.085) * step(-0.01, 0.02, p.z);
                    let dirt = near(p.y, 0.900, 0.035) * 0.20 * step(-0.2, 0.5, noise(p * 13.0));
                    one * worn(p) * (1.0 + 0.16 * elbow - dirt) * if inside { 0.30 } else { 1.0 }
                })
                .dyed(&|p| who.slate(p), SLATE)
                .tied(|p| who.tie_coat(p))
                .woven(|p| who.weave_coat(p, TILE)),
            Part::Vest => net(&|p| who.vest(p), v(-0.245, 0.868, -0.190), v(0.245, 1.52, 0.200), 0.0066 * coarse).painted(&|p| who.vest(p).min(who.trousers(p)), |p, _| one * worn(p)).dyed(&|p| who.slate(p), SLATE).tied(|p| who.tie_coat(p)).woven(|p| who.weave_coat(p, TILE)),
            Part::Zip => net(
                &|p| {
                    let d = who.jacket(p);
                    let x = p.x - Person::zip_line(p.y);
                    let front = both(both(d - 0.0018, -0.0030 - d, 0.0010), x.abs() - 0.0040, 0.0012).max(0.900 - p.y).max(p.y - 1.535);
                    // And the zips of the pockets.
                    let side = both(both(d - 0.0016, -0.0060 - d, 0.0010), Person::pocket(p) - 0.0044, 0.0014);
                    // Piping where the two cloths meet across chest and back.
                    let piping = both(both(d - 0.0018, -0.0040 - d, 0.0010), Person::yoke(p).abs() - 0.0030, 0.0012).max(p.x.abs() - 0.178).max((p.x.abs() - 0.135) - (0.1 - p.z.abs()).min(0.0));
                    front.min(side).max(p.z + 0.03).min(piping)
                },
                v(-0.190, 0.878, -0.190), v(0.190, 1.545, 0.175), 0.0016 * coarse.min(1.6),
            )
            .painted(&around, |_, _| one).tied(|p| who.tie_coat(p)).woven(round),
            Part::Cords => net(&|p| if p.z > -0.05 { 1.0 } else { who.cords(p) }, v(-0.060, 1.355, -0.190), v(0.060, 1.530, -0.060), 0.0021 * coarse.min(1.5)).painted(&around, |_, _| one).tied(|p| who.tie_coat(p)).woven(round),
            Part::Hair => net(&|p| who.hair(p), v(-0.105, 1.668, -0.125), v(0.105, 1.840, 0.125), 0.0036 * coarse).painted(&|p| who.hair(p).min(who.head(p)), |p, _| one * (1.0 + noise(p * 90.0) * 0.25)).tied(Person::tie_head).woven(round),
            Part::Trousers => net(
                &|p| {
                    // However coarse the net, it never ties one leg to the other.
                    let gap = (0.0045 * coarse - p.x.abs()).min((0.778 - p.y) * 0.5);
                    who.trousers(p).max(gap)
                },
                v(-0.225, 0.085, -0.185), v(0.225, 1.030, 0.185), 0.0064 * coarse,
            ).painted(&around, |p, _| {
                let knee = rubbed([Bone::ShinL, Bone::ShinR], p, 0.095) * step(0.0, -0.02, p.z);
                let mud = step(0.300, 0.150, p.y) * step(-0.35, 0.5, noise(p * 11.0));
                one * worn(p) * (1.0 + 0.85 * knee * (0.7 + 0.3 * noise(p * 60.0))) + v(0.62, 0.50, 0.36) * 0.55 * mud
            }).tied(|p| who.tie_legs(p)).woven(|p| who.weave_legs(p, TILE)),
            Part::Face => net(&|p| both(who.head(p), 1.60 - p.y, 0.004), v(-0.105, 1.590, -0.125), v(0.105, 1.830, 0.125), 0.0040 * coarse)
                .painted(&around, |p, _| {
                    // A little red on the cheeks.
                    let warm = near(p.y, 1.655, 0.03) * near(p.x.abs(), 0.045, 0.03);
                    one * (1.0 + noise(p * 55.0) * 0.03) * v(1.0 + 0.05 * warm, 1.0 - 0.02 * warm, 1.0 - 0.03 * warm)
                })
                .tied(Person::tie_head).woven(round),
            Part::Gaiter => net(&|p| who.gaiter(p), v(-0.105, 1.465, -0.135), v(0.105, 1.700, 0.110), 0.0042 * coarse).painted(&around, |p, _| one * worn(p)).tied(Person::tie_head).woven(round),
            Part::Lens => net(&|p| Person::shades(p, false), v(-0.100, 1.650, -0.125), v(0.100, 1.710, 0.060), 0.0019 * coarse.min(1.5)).painted(&|_| 1.0, |_, _| one).tied(Person::tie_head).woven(round),
            Part::Frame => net(&|p| Person::shades(p, true), v(-0.100, 1.680, -0.125), v(0.100, 1.712, 0.060), 0.0022 * coarse.min(1.5)).painted(&|_| 1.0, |_, _| one).tied(Person::tie_head).woven(round),
            Part::Sling => net(&|p| who.sling(p, false), v(-0.225, 0.935, -0.200), v(0.225, 1.560, 0.210), 0.0020 * coarse.min(1.9)).painted(&|p| who.jacket(p).min(who.sling(p, true)), |p, _| one * worn(p)).tied(|p| who.tie_coat(p)).woven(round),
            Part::Pouch => net(&|p| who.sling(p, true), v(-0.150, 1.120, 0.040), v(0.120, 1.400, 0.215), 0.0045 * coarse).painted(&|p| who.jacket(p).min(who.sling(p, true)), |p, _| one * worn(p)).tied(|p| who.tie_coat(p)).woven(round),
            Part::Straps => net(&|p| who.straps(p), v(-0.225, 1.115, -0.200), v(0.225, 1.600, 0.200), 0.0021 * coarse.min(1.9)).painted(&|p| who.jacket(p).min(who.straps(p)), |p, _| one * worn(p)).tied(|p| who.tie_coat(p)).woven(round),
            Part::Buckle => net(&|p| who.buckle(p), v(-0.225, 1.160, -0.205), v(0.225, 1.450, -0.030), 0.0021 * coarse.min(1.4)).painted(&|p| who.jacket(p).min(who.buckle(p)), |_, _| one).tied(|p| who.tie_coat(p)).woven(round),
            Part::Thread => who.threads().tied(|p| if p.y > 0.90 { who.tie_coat(p) } else { who.tie_legs(p) }).woven(round),
            Part::Sleeve => net(&Person::own_sleeve, v(-0.068, -0.575, -0.066), v(0.068, -0.006, 0.076), 0.0040 * coarse)
                .painted(&|q| Person::own_sleeve(q).min(Person::hand(q)), |q, _| one * worn(q))
                .dyed(&|q| -0.063 - q.y, SLATE)
                .tied(|_| vec![(Bone::HandR, 1.0)]).woven(|q| (0, q.x.atan2(q.z) / TAU + 0.5, 1.0, q.y / TILE)),
            Part::Upper => net(&Person::upper, foot_lo, foot_hi, 0.0038 * coarse)
                .painted(&foot, |p, _| one * (1.0 + noise(p * 40.0) * 0.03))
                .dyed(
                    &|p| {
                        // Heel, toe and a band across the side, of a darker stuff.
                        let g = -bones::ANKLE;
                        let heel = (0.012 - p.z - (p.y - g - 0.05) * 0.35).max(p.y - g - 0.0905);
                        let cap = p.z + (p.x * 9.0).powi(2) * 0.030 - (p.y - g - 0.03).max(0.0) * 0.8 + 0.1565;
                        let band = ((p.z + 0.040 + (p.y - g - 0.05) * 0.95).abs() - 0.0125).max(0.024 - (p.x - 0.002).abs());
                        heel.min(cap).min(band)
                    },
                    Vec3::splat(0.38),
                )
                .tied(Person::tie_shoe).woven(lying),
            Part::Midsole => net(&Person::midsole, foot_lo, foot_hi, 0.0033 * coarse).painted(&foot, |p, _| one * (1.0 + noise(p * 40.0) * 0.02) * if p.y < -bones::ANKLE + Person::toe_spring(p.z) + 0.0095 { 0.10 } else { 1.0 }).tied(Person::tie_shoe).woven(lying),
            Part::Outsole => net(&Person::outsole, foot_lo, foot_hi, 0.0034 * coarse).painted(&foot, |_, _| one).tied(Person::tie_shoe).woven(lying),
            Part::Laces => net(&|q| Person::laces(q).min(Person::tongue(q)), v(-0.036, -0.034, -0.128), v(0.036, 0.070, -0.004), 0.0016 * coarse.min(2.0)).painted(&|q| foot(q).min(Person::laces(q)), |p, _| if Person::laces(p) < 0.0012 { one } else { one * 0.40 }).tied(Person::tie_shoe).woven(lying),
            Part::Sock => net(&Person::sock, v(-0.05, -0.04, -0.05), v(0.05, 0.110, 0.055), 0.0044 * coarse).painted(&foot, |_, _| one).tied(|_| vec![(Bone::ShinR, 1.0)]).woven(round),
            Part::Hand => net(&Person::hand, hand_lo, hand_hi, 0.0027 * coarse).painted(&hand, |p, _| one * (1.0 + noise(p * 70.0) * 0.035)).tied(Person::tie_hand).woven(round),
            Part::HalfGlove => net(&|q| Person::glove(q, false), hand_lo, hand_hi, 0.0026 * coarse).painted(&hand, |p, _| one * (1.0 + noise(p * 70.0) * 0.04)).tied(Person::tie_hand).woven(round),
            Part::Glove => net(&|q| Person::glove(q, true), hand_lo, hand_hi, 0.0026 * coarse).painted(&hand, |p, _| one * (1.0 + noise(p * 70.0) * 0.04)).tied(Person::tie_hand).woven(round),
            Part::Strap => net(&Person::strap, hand_lo, hand_hi, 0.0020 * coarse.min(1.6)).painted(&hand, |_, _| one).tied(Person::tie_hand).woven(round),
            Part::Guard => net(&Person::guard, hand_lo, hand_hi, 0.0020 * coarse.min(1.6)).painted(&hand, |_, _| one).tied(Person::tie_hand).woven(round),
            Part::Grip => net(&Person::grip, hand_lo, hand_hi, 0.0020 * coarse.min(1.6)).painted(&hand, |_, _| one).tied(Person::tie_hand).woven(round),
        }
    }

    /// Set at its place on the body at rest, both of a pair as one.
    pub fn worn(self, made: &Skin) -> Skin {
        if !self.paired() {
            return made.clone();
        }
        let g = bones::rest();
        let right = if self.on_hand() {
            // The hand's own frame, then the joint's.
            let turn = Mat4::from_quat(bones::hand_turn(1.0));
            made.clone().moved(g[Bone::HandR as usize] * turn)
        } else {
            made.clone().moved(g[Bone::FootR as usize])
        };
        let left = right.mirrored();
        right.with(&left)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn volume(s: &Skin) -> f32 {
        s.idx.chunks(3).map(|t| s.pos[t[0] as usize].dot(s.pos[t[1] as usize].cross(s.pos[t[2] as usize])) / 6.0).sum()
    }

    /// Every edge is shared by exactly two triangles, once the seams of the weave are
    /// closed.
    fn holes(s: &Skin) -> Vec<(Vec3, usize)> {
        let mut first = std::collections::HashMap::new();
        let id: Vec<u32> = s.pos.iter().enumerate().map(|(i, p)| *first.entry(p.to_array().map(f32::to_bits)).or_insert(i as u32)).collect();
        let mut edges = std::collections::HashMap::new();
        for t in s.idx.chunks(3) {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                let (a, b) = (id[a as usize], id[b as usize]);
                *edges.entry((a.min(b), a.max(b))).or_insert(0) += 1;
            }
        }
        edges.into_iter().filter(|(_, n)| n % 2 != 0).map(|(e, n)| (s.pos[e.0 as usize], n)).take(6).collect()
    }

    #[test]
    fn every_part_is_closed_and_faces_outward() {
        let who = Person::new(2.0);
        let mut torn = Vec::new();
        for p in PARTS {
            let s = p.make(&who, 2.0);
            assert!(s.pos.len() > 100, "{p:?} is hardly there: {}", s.pos.len());
            assert!(volume(&s) > 0.0, "{p:?} is inside out");
            if let Some(at) = holes(&s).first() {
                torn.push((p, at.0));
            }
            assert!([s.nor.len(), s.uv.len(), s.tan.len(), s.color.len(), s.bones.len(), s.weights.len()].iter().all(|n| *n == s.pos.len()), "{p:?}");
            assert!(s.nor.iter().all(|n| (n.length() - 1.0).abs() < 1e-3) && s.weights.iter().all(|w| (w.iter().sum::<f32>() - 1.0).abs() < 1e-3), "{p:?}");
            let m = s.mirrored();
            assert!((volume(&m) - volume(&s)).abs() < 1e-5, "{p:?} is inside out in the mirror");
        }
        assert!(torn.is_empty(), "holes in {torn:?}");
    }

    #[test]
    fn it_is_the_size_of_a_person() {
        let who = Person::new(2.0);
        let all = [Part::Jacket, Part::Trousers, Part::Upper, Part::Hand].map(|p| p.worn(&p.make(&who, 2.0)));
        let ends = |s: &Skin, k: usize| (s.pos.iter().map(|p| p[k]).fold(f32::MAX, f32::min), s.pos.iter().map(|p| p[k]).fold(f32::MIN, f32::max));
        let (jacket, legs, shoes) = (&all[0], &all[1], &all[2]);
        assert!((1.80..1.87).contains(&ends(jacket, 1).1), "{:?}", ends(jacket, 1));
        assert!(ends(legs, 1).0 < 0.16 && ends(shoes, 1).0 < 0.03 && ends(shoes, 1).0 > 0.0);
        // No wider at the hips than a doorway, and a shoe is a shoe.
        assert!((0.34..0.48).contains(&(ends(legs, 0).1 - ends(legs, 0).0)), "{:?}", ends(legs, 0));
        assert!((0.24..0.32).contains(&(ends(shoes, 2).1 - ends(shoes, 2).0)), "{:?}", ends(shoes, 2));
        // Hands on both sides, the thumbs in front.
        assert!((ends(&all[3], 0).0 + ends(&all[3], 0).1).abs() < 0.01);
    }

    #[test]
    fn skins_stay_whole_when_they_bend() {
        // Knees and elbows folded as far as they go: nothing is torn off or crumpled to nothing.
        let who = Person::new(2.0);
        let rest = bones::rest();
        let mut pose = bones::Pose::default();
        for (b, a) in [(Bone::ShinL, -2.1f32), (Bone::ShinR, -2.1), (Bone::ForeL, 2.2), (Bone::ForeR, 2.2), (Bone::ThighL, 1.8), (Bone::ArmR, 2.6)] {
            pose.turn[b as usize] = bones::euler(a, 0.0, 0.0);
        }
        let skinning: Vec<Mat4> = pose.globals().iter().zip(&rest).map(|(g, r)| *g * r.inverse()).collect();
        for p in [Part::Jacket, Part::Trousers] {
            let s = p.make(&who, 2.0);
            let bent: Vec<Vec3> = (0..s.pos.len()).map(|i| (0..4).map(|k| skinning[s.bones[i][k] as usize].transform_point3(s.pos[i]) * s.weights[i][k]).sum()).collect();
            let area = |v: &[Vec3]| s.idx.chunks(3).map(|t| (v[t[1] as usize] - v[t[0] as usize]).cross(v[t[2] as usize] - v[t[0] as usize]).length() * 0.5).sum::<f32>();
            let (before, after) = (area(&s.pos), area(&bent));
            assert!((after / before - 1.0).abs() < 0.16, "{p:?}: {before} m2 became {after}");
            let long = s.idx.chunks(3).flat_map(|t| [(t[0], t[1]), (t[1], t[2])]).map(|(a, b)| bent[a as usize].distance(bent[b as usize])).fold(0.0, f32::max);
            let worst = s.idx.chunks(3).flat_map(|t| [(t[0], t[1]), (t[1], t[2])]).max_by(|a, b| bent[a.0 as usize].distance(bent[a.1 as usize]).total_cmp(&bent[b.0 as usize].distance(bent[b.1 as usize]))).unwrap();
            let at = |i: u32| (s.pos[i as usize], s.bones[i as usize], s.weights[i as usize]);
            assert!(long < 0.12, "{p:?} is stretched to {long} m between {:?} and {:?}", at(worst.0), at(worst.1));
        }
    }
}
