//! The city's traffic, the same on every machine at every moment.
//!
//! Where a car is follows from the city's seed and the clock of the world alone, so that
//! nobody has to send cars to anybody: whoever has the same clock sees, and is hit by,
//! the same cars in the same places.
//!
//! Signals change in a checkerboard: while streets along x have green at one crossing,
//! those along z have it at the next. From one stop line to the next a car takes half a
//! turn of the signals, standing at red included. All who go straight on move alike,
//! those further back in a queue a little later, which is why they never touch. Some go
//! round their block instead and turn right at every corner, always first at the line, and
//! some change lanes where a place is kept free for them in both.

use crate::city::{BLOCKS, PITCH};
use crate::rng::Rng;
use crate::world::{Role, Solid, Surface};
use glam::{Quat, Vec3};
use std::f32::consts::{FRAC_PI_2, TAU};

/// Middle of the road to its kerb, and one of its four lanes.
pub const ROAD: f32 = 6.3;
pub const LANE: f32 = ROAD / 2.0;
/// Seconds between green for one street and green for the one across, and a full turn.
const HALF: f32 = 16.0;
const TURN: f32 = HALF * 2.0;
/// Green, then amber, then nobody.
const GREEN: f32 = 10.0;
const AMBER: f32 = 2.5;
/// Metres a second between crossings and round corners, and how hard they pull and brake.
const PACE: f32 = 13.2;
const CORNER: f32 = 5.0;
const PULL: f32 = 3.0;
const BRAKE: f32 = 3.4;
/// Bumper of the first in line to the middle of the crossing, room between two, how much
/// later the next one starts, and how many wait in one lane.
const LINE: f32 = 11.2;
const ROOM: f32 = 2.2;
const DELAY: f32 = 1.0;
const QUEUE: usize = 3;
/// Radius of a right turn.
const BEND: f32 = 3.0;
/// Blocks on the way round for those who only go straight, the city's own and one more at
/// either end.
const CELLS: i32 = BLOCKS + 2;
/// Cars in the city.
pub const CARS: usize = 1000;
/// From here on a car hurts.
const HURTS: f32 = 3.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Model {
    Sedan,
    Taxi,
    Coupe,
    Hatch,
    Van,
    Bus,
}

impl Model {
    pub const ALL: [Model; 6] = [Model::Sedan, Model::Taxi, Model::Coupe, Model::Hatch, Model::Van, Model::Bus];

    /// From bumper to bumper.
    pub const fn length(self) -> f32 {
        match self {
            Model::Sedan | Model::Taxi => 4.75,
            Model::Coupe => 4.45,
            Model::Hatch => 4.15,
            Model::Van => 6.3,
            Model::Bus => 11.6,
        }
    }

    /// What is solid of it: boxes in its own frame, facing -Z. Middle, then half sizes.
    pub fn boxes(self) -> &'static [(Vec3, Vec3)] {
        const fn b(z: f32, y: f32, w: f32, h: f32, l: f32) -> (Vec3, Vec3) {
            (Vec3::new(0.0, y, z), Vec3::new(w, h, l))
        }
        const SEDAN: [(Vec3, Vec3); 2] = [b(0.0, 0.58, 0.92, 0.38, 2.36), b(0.22, 1.18, 0.74, 0.26, 1.10)];
        const COUPE: [(Vec3, Vec3); 2] = [b(0.0, 0.52, 0.93, 0.34, 2.20), b(0.30, 1.05, 0.72, 0.22, 0.95)];
        const HATCH: [(Vec3, Vec3); 2] = [b(0.0, 0.60, 0.89, 0.38, 2.05), b(0.42, 1.23, 0.74, 0.28, 1.25)];
        const VAN: [(Vec3, Vec3); 1] = [b(0.0, 1.35, 1.02, 1.12, 3.12)];
        const BUS: [(Vec3, Vec3); 1] = [b(0.0, 1.66, 1.26, 1.42, 5.78)];
        match self {
            Model::Sedan | Model::Taxi => &SEDAN,
            Model::Coupe => &COUPE,
            Model::Hatch => &HATCH,
            Model::Van => &VAN,
            Model::Bus => &BUS,
        }
    }

    /// Half its width, and its height.
    pub fn girth(self) -> (f32, f32) {
        self.boxes().iter().fold((0.0, 0.0), |a, b| (a.0.max(b.1.x), a.1.max(b.0.y + b.1.y)))
    }
}

/// Which way a car goes for good.
#[derive(Clone, Copy, Debug)]
enum Way {
    /// Along one street: which axis, which line, up or down it, where it is at the start,
    /// and whether it changes between the two lanes.
    Straight { along_x: bool, line: i32, dir: i32, cell: i32, lane: usize, weaves: bool },
    /// Round a block, by right turns; which corner it waits at first.
    Round { block: (i32, i32), corner: i32 },
}

#[derive(Clone, Copy, Debug)]
pub struct Car {
    pub model: Model,
    /// Something to choose its colour by.
    pub shade: u32,
    way: Way,
    /// Middle of the car to the middle of the crossing when it waits there.
    back: f32,
    /// How much later than the first in line it does everything.
    late: f32,
}

/// A car at a moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    /// Middle of the car on the ground.
    pub pos: Vec3,
    /// It faces -Z turned by this.
    pub yaw: f32,
    pub speed: f32,
    /// On the brakes, standing or getting there.
    pub braking: bool,
    /// Indicator: -1 left, 1 right.
    pub signs: i8,
    /// Metres it has rolled, for the wheels.
    pub rolled: f32,
}

impl Pose {
    pub fn rot(&self) -> Quat {
        Quat::from_rotation_y(self.yaw)
    }

    pub fn vel(&self) -> Vec3 {
        self.rot() * Vec3::NEG_Z * self.speed
    }
}

/// How far along its leg a car is, by time: made once, looked up ever after.
struct Drive {
    step: Vec<(f32, f32)>,
}

const TICKS: f32 = 60.0;

impl Drive {
    /// Over `length` metres in `secs`, no faster than `limit` says at a place.
    fn new(length: f32, secs: f32, limit: impl Fn(f32) -> f32) -> Self {
        let dt = 1.0 / TICKS;
        let n = (secs * TICKS) as usize + 2;
        let (mut s, mut v) = (0.0f32, 0.0f32);
        let mut step = Vec::with_capacity(n);
        for _ in 0..n {
            step.push((s, v));
            // Slow enough for everything ahead, and to stand at the end.
            // The last bit ever more gently.
            let left = (length - s).max(0.0);
            let mut allowed = (2.0 * BRAKE * left).sqrt().min(left * 4.0 + 0.02);
            for k in 0..300 {
                let ahead = k as f32 * 0.1;
                let l = limit(s + ahead);
                allowed = allowed.min((l * l + 2.0 * BRAKE * (ahead - 0.1).max(0.0)).sqrt());
            }
            v = (v + PULL * dt).min(allowed);
            s = (s + v * dt).min(length);
            if length - s < 0.01 {
                (s, v) = (length, 0.0);
            }
        }
        Self { step }
    }

    /// Metres, metres a second, and whether it is slowing down or stands.
    fn at(&self, t: f32) -> (f32, f32, bool) {
        let x = (t * TICKS).clamp(0.0, (self.step.len() - 2) as f32);
        let k = x as usize;
        let (a, b) = (self.step[k], self.step[k + 1]);
        let f = x - k as f32;
        (a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f, b.1 < a.1 - 0.01 || b.1 < 0.1)
    }
}

pub struct Traffic {
    pub cars: Vec<Car>,
    ahead: Drive,
    corner: Drive,
}

/// Where a street runs, counted from one edge of the city.
fn line_at(k: i32) -> f32 {
    (k as f32 - BLOCKS as f32 * 0.5) * PITCH
}

/// Whether anybody drives there. The two avenues in the middle end at the Spire.
fn driven(line: i32) -> bool {
    line != BLOCKS / 2
}

/// What the signals of a crossing show, for the street along x and the one along z: 0
/// green, 1 amber, 2 red. Crossings are one of two kinds, by [`kind`].
pub fn signals(kind: i32, clock: f64) -> [usize; 2] {
    let show = |begin: f32| {
        let t = (clock - begin as f64).rem_euclid(TURN as f64) as f32;
        if t < GREEN { 0 } else if t < GREEN + AMBER { 1 } else { 2 }
    };
    let x = (kind.rem_euclid(2)) as f32 * HALF;
    [show(x), show(x + HALF)]
}

/// Which of the two kinds of crossings the one of these two lines is.
pub fn kind(i: i32, j: i32) -> i32 {
    (i + j).rem_euclid(2)
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Length of a leg round a corner.
fn corner_length() -> f32 {
    PITCH - 2.0 * (LANE * 1.5 + BEND) + FRAC_PI_2 * BEND
}

impl Traffic {
    pub fn new(seed: u64) -> Self {
        let mut r = Rng::new(seed ^ 0x007A_FF1C);
        let mut cars = Vec::new();
        let pick = |r: &mut Rng, long: bool| match r.f() {
            x if x < 0.36 => Model::Sedan,
            x if x < 0.48 => Model::Taxi,
            x if x < 0.60 => Model::Coupe,
            x if x < 0.82 => Model::Hatch,
            x if x < 0.93 || !long => Model::Van,
            _ => Model::Bus,
        };
        // Round their blocks first, for they need the front of the lane by the kerb.
        for i in 0..BLOCKS {
            for j in 0..BLOCKS {
                if ![i, i + 1, j, j + 1].into_iter().all(driven) || r.f() > 0.42 {
                    continue;
                }
                let model = [Model::Taxi, Model::Hatch, Model::Sedan, Model::Taxi][r.below(4)];
                cars.push(Car { model, shade: r.next_u64() as u32, way: Way::Round { block: (i, j), corner: r.below(4) as i32 }, back: LINE + model.length() * 0.5, late: 0.0 });
            }
        }
        // Then queues along every street, until there are enough.
        let mut lanes = Vec::new();
        for along_x in [true, false] {
            for line in (0..=BLOCKS).filter(|k| driven(*k)) {
                for dir in [-1, 1] {
                    for cell in 0..CELLS {
                        // Only those whose signal turns green when the clock begins.
                        let here = kind(cell - 1, line);
                        if here == !along_x as i32 {
                            lanes.push((along_x, line, dir, cell));
                        }
                    }
                }
            }
        }
        for k in 0..lanes.len() {
            let j = k + r.below(lanes.len() - k);
            lanes.swap(k, j);
        }
        for (along_x, line, dir, cell) in lanes {
            // The lane by the kerb leaves its first place to those who turn.
            let mut back = [LINE, LINE + Model::Sedan.length() + ROOM];
            for q in 0..QUEUE {
                let mut place = |r: &mut Rng, back: &mut f32, lane: usize, weaves: bool, model: Model| {
                    let way = Way::Straight { along_x, line, dir, cell, lane, weaves };
                    cars.push(Car { model, shade: r.next_u64() as u32, way, back: *back + model.length() * 0.5, late: (q + lane) as f32 * DELAY });
                    *back += model.length() + ROOM;
                };
                if q > 0 && r.f() < 0.10 {
                    // Room beside it in both lanes, from further back than either.
                    let mut at = back[0].max(back[1]);
                    let model = [Model::Hatch, Model::Sedan, Model::Coupe][r.below(3)];
                    place(&mut r, &mut at, q % 2, true, model);
                    back = [at, at];
                    continue;
                }
                for (lane, back) in back.iter_mut().enumerate() {
                    if r.f() < 0.66 && *back < 34.0 && (lane == 0 || q + 1 < QUEUE) {
                        let model = pick(&mut r, lane == 1);
                        place(&mut r, back, lane, false, model);
                    }
                }
            }
            if cars.len() >= CARS {
                break;
            }
        }
        cars.truncate(CARS);
        let bend = LANE * 1.5 + BEND;
        // Of whoever turns the middle is `back` before the crossing at the start.
        let entry = LINE + Model::Sedan.length() * 0.5 - bend;
        let round = move |s: f32| if (entry - 0.5..entry + FRAC_PI_2 * BEND + 0.5).contains(&s) { CORNER } else { PACE * 0.86 };
        Self { cars, ahead: Drive::new(PITCH, HALF, |_| PACE), corner: Drive::new(corner_length(), TURN, round) }
    }

    /// Where a car is.
    pub fn pose(&self, car: usize, clock: f64) -> Pose {
        let c = &self.cars[car];
        let t = clock - c.late as f64;
        match c.way {
            Way::Straight { along_x, line, dir, cell, lane, weaves } => {
                let leg = (t / HALF as f64).floor();
                let (s, speed, braking) = self.ahead.at((t - leg * HALF as f64) as f32);
                let n = leg as i64;
                let at = (cell as i64 + n * dir as i64).rem_euclid(CELLS as i64) as i32 - 1;
                let along = line_at(at) + dir as f32 * (s - c.back);
                // In the other lane every second block.
                let (mut across, mut lean, mut signs) = ((lane as f32 + 0.5) * LANE, 0.0, 0i8);
                if weaves {
                    let out = (n + lane as i64).rem_euclid(2) as f32;
                    let k = smooth((s - 38.0) / 34.0);
                    let slope = if (38.0..72.0).contains(&s) { 6.0 * ((s - 38.0) / 34.0) * (1.0 - (s - 38.0) / 34.0) / 34.0 } else { 0.0 };
                    let way = 1.0 - 2.0 * out;
                    across = (out + way * k + 0.5) * LANE;
                    lean = (way * slope * LANE).atan();
                    signs = if (26.0..70.0).contains(&s) { way as i8 } else { 0 };
                }
                let d = dir as f32;
                let rolled = (n.rem_euclid(1 << 12)) as f32 * PITCH + s;
                // Right of the middle: +z for whoever goes along +x, -x along +z.
                let (pos, yaw) = if along_x { (Vec3::new(along, 0.0, line_at(line) + d * across), -FRAC_PI_2 * d) } else { (Vec3::new(line_at(line) - d * across, 0.0, along), if d > 0.0 { std::f32::consts::PI } else { 0.0 }) };
                Pose { pos: wrapped(pos, along_x), yaw: yaw - lean, speed, braking, signs, rolled }
            }
            Way::Round { block: (i, j), corner } => {
                // Its signal is green with those of this kind.
                let begin = kind(i + 1, j) as f64 * HALF as f64;
                let t = t - begin;
                let leg = (t / TURN as f64).floor();
                let (s, speed, braking) = self.corner.at((t - leg * TURN as f64) as f32);
                let k = (corner as i64 + leg as i64).rem_euclid(4);
                // The crossing it waits at, and the way it faces there: +x, +z, -x, -z.
                let (ci, cj) = [(i + 1, j), (i + 1, j + 1), (i, j + 1), (i, j)][k as usize];
                let ahead = [Vec3::X, Vec3::Z, Vec3::NEG_X, Vec3::NEG_Z][k as usize];
                let right = [Vec3::Z, Vec3::NEG_X, Vec3::NEG_Z, Vec3::X][k as usize];
                let facing = [-FRAC_PI_2, -2.0 * FRAC_PI_2, -3.0 * FRAC_PI_2, 0.0][k as usize];
                let mid = Vec3::new(line_at(ci), 0.0, line_at(cj));
                let (lane, bend) = (LANE * 1.5, LANE * 1.5 + BEND);
                let entry = c.back - bend;
                let arc = FRAC_PI_2 * BEND;
                let (pos, yaw) = if s < entry {
                    (mid + right * lane - ahead * (c.back - s), facing)
                } else if s < entry + arc {
                    let a = (s - entry) / BEND;
                    let pivot = mid + (right - ahead) * bend;
                    (pivot + (ahead * a.sin() - right * a.cos()) * BEND, facing - a)
                } else {
                    (mid - ahead * lane + right * (bend + s - entry - arc), facing - FRAC_PI_2)
                };
                let signs = if s < entry + arc || s > corner_length() - 30.0 { 1 } else { 0 };
                Pose { pos, yaw, speed, braking, signs, rolled: (leg as i64).rem_euclid(1 << 12) as f32 * corner_length() + s }
            }
        }
    }

    /// Cars whose middle is within `reach` of a place, with where they are.
    pub fn near(&self, at: Vec3, reach: f32, clock: f64) -> impl Iterator<Item = (usize, Pose)> + '_ {
        (0..self.cars.len()).filter_map(move |k| {
            // Whoever keeps to a street far from here can be left out without a look.
            if let Way::Straight { along_x, line, .. } = self.cars[k].way
                && (if along_x { at.z } else { at.x } - line_at(line)).abs() > reach + ROAD
            {
                return None;
            }
            let p = self.pose(k, clock);
            ((p.pos.x - at.x).hypot(p.pos.z - at.z) < reach).then_some((k, p))
        })
    }

    /// What is solid of a car standing like this.
    pub fn solids(&self, car: usize, pose: &Pose) -> impl Iterator<Item = Solid> + '_ {
        let (rot, at) = (pose.rot(), pose.pos);
        self.cars[car].model.boxes().iter().map(move |(c, h)| Solid { center: at + rot * *c, half: *h, rot, ..Solid::from_min_max(Vec3::ZERO, Vec3::ONE, Surface::Metal, Role::Prop) })
    }

    /// Whether a body with its feet at `feet`, this wide and high, is run into by the
    /// front of a moving car: where that front is and how fast it comes.
    pub fn hit(&self, car: usize, pose: &Pose, feet: Vec3, radius: f32, height: f32) -> Option<Vec3> {
        if pose.speed < HURTS {
            return None;
        }
        let model = self.cars[car].model;
        let local = pose.rot().inverse() * (feet - pose.pos);
        let (half, top) = model.girth();
        // On its bonnet or its roof, or clear above it, one is not in its way.
        let bonnet = model.boxes()[0];
        let lid = if local.z < bonnet.0.z - bonnet.1.z + 1.2 { bonnet.0.y + bonnet.1.y } else { top };
        if local.y > lid - 0.30 || local.y + height < 0.25 {
            return None;
        }
        let front = -model.length() * 0.5;
        let deep = local.z - front;
        // A stride deep at the most: whoever is further back came from the side.
        let reach = pose.speed / 60.0 + 0.25;
        (local.x.abs() < half + radius * 0.7 && (-radius..reach).contains(&deep)).then(|| pose.vel())
    }
}

/// Off one end of the city and on at the other.
fn wrapped(mut p: Vec3, along_x: bool) -> Vec3 {
    let long = CELLS as f32 * PITCH;
    let v = if along_x { &mut p.x } else { &mut p.z };
    *v = (*v + long * 0.5).rem_euclid(long) - long * 0.5;
    p
}

/// Shortest way from one heading to another.
pub fn turn_between(a: f32, b: f32) -> f32 {
    (b - a + TAU * 0.5).rem_euclid(TAU) - TAU * 0.5
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Corners of a car on the ground.
    fn outline(t: &Traffic, k: usize, p: &Pose) -> ([glam::Vec2; 4], [glam::Vec2; 2]) {
        let m = t.cars[k].model;
        let (w, l) = (m.girth().0, m.length() * 0.5);
        let f = |x: f32, z: f32| {
            let v = p.pos + p.rot() * Vec3::new(x, 0.0, z);
            glam::Vec2::new(v.x, v.z)
        };
        let axis = |v: Vec3| {
            let v = p.rot() * v;
            glam::Vec2::new(v.x, v.z)
        };
        ([f(-w, -l), f(w, -l), f(w, l), f(-w, l)], [axis(Vec3::X), axis(Vec3::Z)])
    }

    /// Metres between two cars, below zero when they overlap.
    fn gap(a: &([glam::Vec2; 4], [glam::Vec2; 2]), b: &([glam::Vec2; 4], [glam::Vec2; 2])) -> f32 {
        a.1.iter()
            .chain(&b.1)
            .map(|n| {
                let span = |c: &[glam::Vec2; 4]| c.iter().fold((f32::MAX, f32::MIN), |s, p| (s.0.min(p.dot(*n)), s.1.max(p.dot(*n))));
                let (x, y) = (span(&a.0), span(&b.0));
                (x.0 - y.1).max(y.0 - x.1)
            })
            .fold(f32::MIN, f32::max)
    }

    #[test]
    fn nobody_drives_through_anybody() {
        for seed in [crate::DEFAULT_SEED, 1, 2] {
            let t = Traffic::new(seed);
            assert_eq!(t.cars.len(), CARS);
            // Two turns of the signals, four times a second, and a moment weeks later.
            for k in 0..256 {
                let clock = k as f64 * 0.25 + if k % 5 == 0 { 2_000_000.0 } else { 0.0 };
                let mut at: Vec<(usize, Pose)> = (0..CARS).map(|c| (c, t.pose(c, clock))).collect();
                at.sort_by(|a, b| a.1.pos.x.total_cmp(&b.1.pos.x));
                let shape: Vec<_> = at.iter().map(|(c, p)| outline(&t, *c, p)).collect();
                for i in 0..at.len() {
                    for j in i + 1..at.len() {
                        if at[j].1.pos.x - at[i].1.pos.x > 13.0 {
                            break;
                        }
                        if (at[j].1.pos.z - at[i].1.pos.z).abs() < 13.0 {
                            let g = gap(&shape[i], &shape[j]);
                            assert!(g > 0.25, "seed {seed} at {clock}: {:?} and {:?} are {g} m apart\n{:?}\n{:?}", t.cars[at[i].0], t.cars[at[j].0], at[i].1, at[j].1);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn they_stop_at_red_and_go_at_green() {
        let t = Traffic::new(crate::DEFAULT_SEED);
        let (mut waited, mut passed) = (0, 0);
        for k in 0..640 {
            let clock = k as f64 * 0.1;
            for c in 0..CARS {
                let p = t.pose(c, clock);
                // The nearest crossing.
                let cell = |v: f32| (v / PITCH + BLOCKS as f32 * 0.5).round() as i32;
                let (i, j) = (cell(p.pos.x), cell(p.pos.z));
                let off = p.pos - Vec3::new(line_at(i), 0.0, line_at(j));
                let show = signals(kind(i, j), clock);
                let along_x = p.vel().x.abs() > p.vel().z.abs();
                let front = p.pos + p.rot() * Vec3::NEG_Z * t.cars[c].model.length() * 0.5 - Vec3::new(line_at(i), 0.0, line_at(j));
                // Going into a crossing: never at red.
                let (now, side) = if along_x { (front.x * p.vel().x.signum(), front.z) } else { (front.z * p.vel().z.signum(), front.x) };
                if p.speed > 1.0 && (-ROAD - 1.3..-ROAD).contains(&now) && side.abs() < ROAD {
                    assert!(show[!along_x as usize] < 2, "{:?} runs a red light at {clock}: {off}", t.cars[c]);
                    passed += 1;
                }
                if p.speed == 0.0 {
                    waited += 1;
                    assert!(p.braking, "whoever stands is on the brakes");
                }
            }
        }
        assert!(passed > 500 && waited > 50_000, "{passed} {waited}");
    }

    #[test]
    fn they_drive_like_cars() {
        let t = Traffic::new(crate::DEFAULT_SEED);
        let (mut turned, mut changed) = (0, 0);
        for c in 0..CARS {
            let (mut last, mut speed) = (t.pose(c, 100.0), t.pose(c, 100.0).speed);
            for k in 1..(70 * 60) {
                let p = t.pose(c, 100.0 + k as f64 / 60.0);
                let step = Vec3::new(p.pos.x - last.pos.x, 0.0, p.pos.z - last.pos.z);
                if step.length() > 100.0 {
                    // Round the end of the world.
                    last = p;
                    continue;
                }
                // Never faster than it says, never a jump, always the way it points.
                assert!((step.length() * 60.0 - (p.speed + last.speed) * 0.5).abs() < 0.6, "{:?}: {} m/s and says {}", t.cars[c], step.length() * 60.0, p.speed);
                assert!((p.speed - speed).abs() < 0.12, "{} then {}", speed, p.speed);
                if step.length() > 0.02 {
                    assert!((p.rot() * Vec3::NEG_Z).dot(step.normalize()) > 0.985, "{:?} slips sideways: {:?}", t.cars[c], p);
                }
                let turn = turn_between(last.yaw, p.yaw);
                assert!(turn.abs() < 0.05, "spun round by {turn}");
                turned += (matches!(t.cars[c].way, Way::Round { .. }) && turn.abs() > 0.01) as usize;
                changed += (matches!(t.cars[c].way, Way::Straight { weaves: true, .. }) && turn.abs() > 0.001) as usize;
                (speed, last) = (p.speed, p);
            }
        }
        assert!(turned > 500 && changed > 500, "{turned} {changed}");
    }

    #[test]
    fn a_clock_is_all_it_takes_to_agree() {
        let (a, b) = (Traffic::new(7), Traffic::new(7));
        for k in 0..CARS {
            for clock in [0.0, 13.37, 86_400.5, 2_592_000.25] {
                assert_eq!(a.pose(k, clock), b.pose(k, clock));
            }
        }
        // And a month is no reason to become imprecise.
        let p = a.pose(3, 2_592_000.0);
        let q = a.pose(3, 2_592_000.0 + (CELLS * 2) as f64 * TURN as f64);
        assert!(p.pos.distance(q.pos) < 0.02 && (p.speed - q.speed).abs() < 0.01);
    }
}
