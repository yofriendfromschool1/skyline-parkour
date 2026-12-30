//! **Floor Is Lava**: one tower of nine set-back tiers, 285 m, climbed by parkour alone.
//!
//! No fans, pads, mats, ladders, pipes or cables: every metre comes from ledges, wall
//! climbs, wallruns, jumps and, in Reborn, swing bars. Each tier has two ways up on
//! opposite faces and a line of small perches for those who climb high. The bot takes
//! one way on each tier, turning a quarter round the tower as it goes.

use super::r#gen::Gen;
use super::pieces::{BALCONY, Face};
use super::{City, Course, District, Kit, Level, Link, LinkKind, Spawn};
use crate::GameMode;
use crate::bot::{Leg, Waypoint};
use crate::rng::Rng;
use crate::world::{Door, DoorKind, Features, Role, Solid, Surface, SwingBar, WaterPool};
use glam::{Quat, Vec2, Vec3};

/// Exact summit beacon dot position, just over the top tier's roof.
pub const LAVA_SUMMIT: Vec3 = Vec3::new(0.0, 286.5, 0.0);
/// Street-level start position facing north toward the tower.
pub const LAVA_SPAWN: Vec3 = Vec3::new(0.0, 0.05, 118.0);
/// Bowl half-extent (~650 × 650 m urban arena).
pub const LAVA_HALF: f32 = 325.0;

/// Roof of each tier, and the half width of the block under it.
const ROOFS: [f32; 9] = [26.0, 54.0, 84.0, 115.0, 147.0, 180.0, 214.0, 249.0, 285.0];
const HALVES: [f32; 9] = [68.0, 61.0, 54.0, 47.0, 40.0, 33.0, 26.0, 19.0, 12.0];
/// How far out from the next tier's wall the walk round a terrace goes: past anything
/// that stands on the terrace, short of its edge.
const RING: f32 = 5.4;

#[derive(Clone, Copy, PartialEq)]
enum Part {
    /// Zig-zag ledges, grab and pull up.
    Ledges,
    /// Two wall-climb boosts up a shaft.
    Shaft,
    /// Along the face on a billboard.
    Wallrun,
    /// Wall to wall between the face and a screen across from it.
    Canyon,
    /// A rail to vault, then a gap to jump.
    Gap,
    /// Through a glass corridor, in one pane and out of the other.
    Glass,
    /// Reborn: swing across a gap. Legacy takes a wallrun there.
    Bar,
}

impl Part {
    fn climbs(self) -> bool {
        matches!(self, Part::Ledges | Part::Shaft)
    }
}

/// The face of each tier the bot goes up.
const SIDES: [usize; 9] = [1, 1, 2, 2, 3, 3, 0, 0, 1];
/// The bot's way up each tier; the other face has the other kind of climbing.
const WAYS: [&[Part]; 9] = {
    use Part::*;
    [
        &[Ledges, Wallrun, Shaft],
        &[Shaft, Canyon, Ledges],
        &[Ledges, Glass, Gap, Shaft],
        &[Shaft, Bar, Ledges],
        &[Ledges, Bar, Shaft],
        &[Shaft, Glass, Ledges],
        &[Ledges, Gap, Shaft],
        &[Ledges, Shaft],
        &[Shaft, Shaft],
    ]
};

struct Look {
    reborn: bool,
    walls: [Surface; 3],
    glass: Surface,
    accent: Surface,
    trim: Surface,
}

impl Look {
    fn of(mode: GameMode) -> Self {
        let reborn = mode == GameMode::Reborn;
        Self {
            reborn,
            walls: if reborn { [Surface::FacadePanel, Surface::FacadeGlass, Surface::FacadeConcrete] } else { [Surface::FacadeBrick, Surface::FacadeConcrete, Surface::FacadePanel] },
            glass: Surface::FacadeGlass,
            accent: if reborn { Surface::RunnerCyan } else { Surface::RunnerOrange },
            trim: if reborn { Surface::NeonCyan } else { Surface::RunnerRed },
        }
    }
}

/// A steel tube from `a` to `b`, to be seen and not touched.
fn strut(g: &mut Gen, a: Vec3, b: Vec3, radius: f32) {
    let d = b - a;
    let len = d.length();
    if len > 0.02 {
        let rot = Quat::from_rotation_arc(Vec3::Y, d / len);
        g.solids.push(Solid::cylinder((a + b) * 0.5, radius, len * 0.5, Surface::Metal, Role::Decor).rotated(rot).tinted(0.22));
    }
}

/// A low rail across the run, for a speed vault.
fn rail(g: &mut Gen, f: Face, s: f32, d: [f32; 2], y: f32, look: &Look) {
    g.solids.push(f.block([s - 0.2, s + 0.2], d, [y, y + 0.9], look.accent, Role::Prop));
    g.solids.push(f.block([s - 0.24, s + 0.24], d, [y + 0.9, y + 0.96], Surface::Metal, Role::Decor));
}

/// Where the runner is on a face, and how far the floor under them goes on.
struct Cursor {
    f: Face,
    s: f32,
    y: f32,
    edge: f32,
    path: Vec<Waypoint>,
}

/// Depth of the line through a balcony.
const LANE: f32 = 1.8;
/// Balcony past a landing that is come at fast.
const OVERSHOOT: f32 = 9.0;
/// Floor left ahead of a runner who is to do something flat next.
const RUN_UP: f32 = 4.5;

impl Cursor {
    fn run(&mut self, s: f32, d: f32) {
        self.path.push(Waypoint::new(self.f.at(s, d, self.y), Leg::Run));
    }

    fn to(&mut self, s: f32, d: f32, leg: Leg) {
        self.path.push(Waypoint::new(self.f.at(s, d, self.y), leg));
    }

    /// A balcony from `a` to where the next part wants the floor to end, and `more` of
    /// it for whoever comes in fast.
    fn land(&mut self, g: &mut Gen, a: f32, edge: f32, more: f32) {
        g.balcony(self.f, a, edge - a + more, self.y, BALCONY);
        self.edge = edge;
    }

    /// `after` is the floor wanted past where this part leaves the runner.
    fn part(&mut self, g: &mut Gen, part: Part, rise: f32, after: f32, first: bool, look: &Look) {
        let (f, s) = (self.f, self.s);
        match part {
            Part::Ledges | Part::Shaft => {
                // Their balconies end a metre and a half short of the length asked for.
                let exit = after + 1.5;
                let (next, mut path) = if part == Part::Shaft { g.chimney(f, s, self.y, rise, exit, !first) } else { g.scaffold(f, s, self.y, rise, exit, 1.6) };
                if part == Part::Ledges {
                    // A glass screen outside the ledges makes a stairwell of them.
                    g.solids.push(f.block([s + 2.0, s + 5.5], [1.9, 2.02], [self.y + 2.6, self.y + rise - 0.7], look.glass, Role::Route));
                }
                self.path.append(&mut path);
                self.y += rise;
                self.s = next;
                self.edge = next + after;
            }
            Part::Wallrun => {
                let edge = self.edge;
                let far = edge + 14.0;
                // Painted as a billboard along the whole run.
                let plate = ((edge.abs() * 3.0) as usize % 8) as f32 / 8.0 + 0.0625;
                g.solids.push(f.block([edge + 0.5, far - 0.5], [0.0, 0.03], [self.y + 0.5, self.y + 4.2], Surface::Plate, Role::Decor).tinted(plate));
                g.solids.push(f.block([edge + 0.4, far - 0.4], [0.02, 0.05], [self.y + 4.3, self.y + 4.45], look.trim, Role::Decor));
                self.run(s, 0.85);
                self.to(far + 2.2, 1.6, Leg::Wallrun(f.wall_side()));
                self.s = far + 4.2;
                self.land(g, far, self.s + after, OVERSHOOT);
            }
            Part::Canyon => {
                let (edge, y) = (self.edge, self.y);
                let far = edge + 24.0;
                // A screen across from the face, hung from it by beams overhead.
                g.solids.push(f.block([edge - 1.0, far + 1.0], [5.2, 5.6], [y - 5.0, y + 6.5], look.glass, Role::Route));
                for h in [1.0, 5.6] {
                    g.solids.push(f.block([edge, far], [5.16, 5.2], [y + h, y + h + 0.25], look.trim, Role::Decor));
                }
                for at in [edge, (edge + far) * 0.5, far] {
                    // And propped from the wall underneath, so it is plain what holds it.
                    strut(g, f.at(at, 0.0, y - 9.0), f.at(at, 5.4, y - 5.0), 0.16);
                    strut(g, f.at(at, 0.0, y - 5.0), f.at(at, 5.4, y - 5.0), 0.12);
                    strut(g, f.at(at, 0.0, y + 6.3), f.at(at, 5.4, y + 6.3), 0.12);
                    strut(g, f.at(at, 0.0, y + 8.8), f.at(at, 5.4, y + 6.4), 0.05);
                }
                self.run(edge - 1.5, 2.0);
                self.to(far + 3.0, 2.6, Leg::Corridor(f.wall_side()));
                self.s = far + 5.0;
                // As deep as the canyon is wide: a kick leaves it at a slant.
                g.balcony(f, far - 0.5, self.s + after + OVERSHOOT - far + 0.5, y, 5.2);
                self.edge = self.s + after;
            }
            Part::Gap => {
                let edge = self.edge;
                rail(g, f, edge - 2.4, [0.0, BALCONY], self.y, look);
                self.run(edge - 3.6, LANE);
                self.to(edge + 7.5, LANE, Leg::Jump);
                self.s = edge + 9.5;
                self.land(g, edge + 5.0, self.s + after, OVERSHOOT);
            }
            Part::Glass => {
                let (edge, y) = (self.edge, self.y);
                let far = edge + 9.0;
                g.balcony(f, edge, far - edge, y, BALCONY);
                g.solids.push(f.block([edge, far], [3.7, 3.82], [y, y + 3.2], look.glass, Role::Route));
                g.solids.push(f.block([edge, far], [0.0, 3.9], [y + 3.2, y + 3.4], Surface::White, Role::Route));
                for (at, n) in [(edge + 0.3, -f.t), (far - 0.3, f.t)] {
                    g.way_doors.push(Door { pos: f.at(at, LANE, y), normal: Vec3::new(n.x, 0.0, n.y), half_width: 1.6, height: 2.9, kind: DoorKind::Pane });
                }
                self.run(edge - 1.0, LANE);
                self.run(far + 1.5, LANE);
                self.s = far + 3.5;
                self.land(g, far, self.s + after, 0.0);
            }
            Part::Bar if look.reborn => {
                let (edge, y) = (self.edge, self.y);
                let at = edge + 5.0;
                let (pos, axis) = (f.at(at, LANE, y + 3.0), Vec3::new(f.n.x, 0.0, f.n.y));
                let half = 1.4;
                let mounts = [f.at(at - 0.5, 0.0, y + 5.6), f.at(at + 0.5, 0.0, y + 5.6)];
                g.bars.push(SwingBar { pos, axis, half_len: half, mounts });
                let rot = Quat::from_rotation_arc(Vec3::Y, axis);
                g.solids.push(Solid::cylinder(pos, 0.068, half, Surface::RunnerRed, Role::Decor).rotated(rot));
                // Both ends hang from brackets bolted to the wall.
                for (end, m) in [(pos - axis * (half + 0.12), mounts[0]), (pos + axis * (half + 0.12), mounts[1])] {
                    let arm = f.at(at + (m - pos).dot(Vec3::new(f.t.x, 0.0, f.t.y)), LANE + (end - pos).dot(axis), y + 5.6);
                    g.solids.push(Solid::block(m, Vec3::splat(0.18), Surface::Metal, Role::Decor).tinted(0.18));
                    strut(g, m, arm, 0.075);
                    strut(g, arm, end, 0.05);
                    strut(g, m - Vec3::Y * 1.6, arm, 0.045);
                    g.solids.push(Solid::block(end, Vec3::splat(0.11), Surface::Metal, Role::Decor).tinted(0.18));
                }
                self.run(edge - 0.3, LANE);
                self.to(edge + 20.0, LANE, Leg::SwingBar);
                self.s = edge + 22.0;
                self.land(g, edge + 14.0, self.s + after, OVERSHOOT);
            }
            Part::Bar => self.part(g, Part::Wallrun, rise, after, first, look),
        }
    }
}

/// The floor each part wants in front of it.
fn lead(next: Option<&Part>) -> f32 {
    match next {
        Some(Part::Wallrun | Part::Bar) => 4.7,
        Some(Part::Gap | Part::Glass | Part::Canyon) => RUN_UP,
        _ => 3.5,
    }
}

/// How far along a face a way goes.
fn length(way: &[Part], reborn: bool) -> f32 {
    way.iter()
        .map(|p| match p {
            Part::Ledges | Part::Shaft => 7.4,
            Part::Wallrun => 23.0,
            Part::Canyon => 33.0,
            Part::Gap => 14.0,
            Part::Glass => 17.0,
            Part::Bar => if reborn { 26.5 } else { 23.0 },
        })
        .sum::<f32>()
        + 3.0
}

/// Lay a way up one face from the floor at `y0` to the roof at `y1`, starting as near to
/// `from` along the face as leaves room for all of it, and the corners free.
fn way_up(g: &mut Gen, f: Face, way: &[Part], y0: f32, y1: f32, from: f32, look: &Look) -> Vec<Waypoint> {
    let rise = (y1 - y0) / way.iter().filter(|p| p.climbs()).count() as f32;
    let (low, high) = (3.5 - f.half, f.half - 3.5 - length(way, look.reborn));
    let start = from.clamp(low, high.max(low));
    let mut c = Cursor { f, s: start, y: y0, edge: start, path: Vec::new() };
    for (i, part) in way.iter().enumerate() {
        c.part(g, *part, rise, lead(way.get(i + 1)), i == 0, look);
    }
    c.run(c.s, -2.0);
    c.path
}

/// The way up the far face from the bot's: shafts where it has ledges first, and so on.
fn other(way: &[Part]) -> &'static [Part] {
    if way[0] == Part::Shaft { &[Part::Ledges, Part::Ledges] } else { &[Part::Shaft, Part::Shaft] }
}

/// Small ledges up a whole face, too far apart for a jump: for climbers who boost.
fn perches(g: &mut Gen, f: Face, y0: f32, y1: f32, look: &Look) {
    let steps = ((y1 - y0) / 4.4).ceil() as usize;
    let h = (y1 - y0) / steps as f32;
    for k in 1..steps {
        let (s, y) = (if k % 2 == 0 { -1.9 } else { 0.3 }, y0 + h * k as f32);
        g.solids.push(f.block([s, s + 1.6], [0.0, 0.9], [y - 0.2, y], Surface::Metal, Role::Route));
        g.solids.push(f.block([s - 0.02, s + 1.62], [0.86, 0.93], [y - 0.22, y + 0.015], look.accent, Role::Decor));
    }
}

/// A great poster on a face nobody climbs.
fn poster(g: &mut Gen, f: Face, y0: f32, y1: f32, k: usize) {
    let (w, h) = (f.half.min(11.0), ((y1 - y0) * 0.55).min(13.0));
    let y = y0 + (y1 - y0 - h) * 0.6;
    g.solids.push(f.block([-w - 0.25, w + 0.25], [0.0, 0.22], [y - 0.25, y + h + 0.25], Surface::Metal, Role::Decor).tinted(0.22));
    g.solids.push(f.block([-w, w], [0.22, 0.28], [y, y + h], Surface::Plate, Role::Decor).tinted((k % 8) as f32 / 8.0 + 0.0625));
}

/// Narrow ledges wrapping the corners of a tier halfway up, to cut from face to face.
fn corner_ledges(g: &mut Gen, half: f32, y: f32, look: &Look) {
    let reach = 2.6;
    for side in 0..4 {
        let f = Face::of(Vec2::ZERO, Vec2::splat(half), side);
        for (a, b) in [(-half - 0.7, -half + reach), (half - reach, half)] {
            g.solids.push(f.block([a, b], [0.0, 0.7], [y - 0.2, y], Surface::Metal, Role::Route));
            g.solids.push(f.block([a, b], [0.68, 0.74], [y - 0.22, y + 0.015], look.accent, Role::Decor));
        }
    }
}

/// Generate the **Floor Is Lava** tower for `mode`.
pub fn generate(seed: u64, mode: GameMode) -> City {
    let look = Look::of(mode);
    let reborn = look.reborn;
    let mut g = Gen::empty(seed);
    let mut r = Rng::new(seed ^ 0x1A7A_6A07 ^ (mode as u64).wrapping_mul(0x9E37_79B9));
    let mut pools: Vec<WaterPool> = Vec::new();

    // The street, and the walls of the bowl.
    g.solids.push(Solid::from_min_max(
        Vec3::new(-LAVA_HALF - 10.0, -6.0, -LAVA_HALF - 10.0),
        Vec3::new(LAVA_HALF + 10.0, 0.0, LAVA_HALF + 10.0),
        if reborn { Surface::White } else { Surface::Asphalt },
        Role::Ground,
    ));
    let (inner, outer) = (LAVA_HALF, LAVA_HALF + 12.0);
    for (min, max) in [((-outer, -outer), (outer, -inner)), ((-outer, inner), (outer, outer)), ((-outer, -inner), (-inner, inner)), ((inner, -inner), (outer, inner))] {
        let rim = if reborn { Surface::FacadeGlass } else { Surface::FacadeConcrete };
        g.solids.push(Solid::from_min_max(Vec3::new(min.0, 0.0, min.1), Vec3::new(max.0, 48.0, max.1), rim, Role::Building).tinted(0.55));
    }

    // The tower.
    for (k, (&roof, &half)) in ROOFS.iter().zip(&HALVES).enumerate() {
        let tint = if reborn { 0.94 } else { r.range(0.7, 0.95) };
        g.building((0, 0), District::Spire, Vec2::splat(-half), Vec2::splat(half), roof, look.walls[k % 3], tint);
        for side in 0..4 {
            let f = Face::of(Vec2::ZERO, Vec2::splat(half), side);
            let y0 = if k == 0 { 0.0 } else { ROOFS[k - 1] };
            // A lit band under each terrace, and a coloured lip on its edge.
            g.solids.push(f.block([-half - 0.1, half + 0.1], [0.0, 0.1], [roof - 1.0, roof - 0.7], look.trim, Role::Decor));
            g.solids.push(f.block([-half - 0.16, half + 0.16], [-0.1, 0.16], [roof - 0.3, roof + 0.01], look.accent, Role::Decor));
            // White or steel fins up the corners.
            g.solids.push(f.block([half - 0.5, half + 0.15], [0.0, 0.15], [y0, roof - 1.0], if reborn { Surface::White } else { Surface::Metal }, Role::Decor));
        }
    }

    // The street door: a glass hall that has to be run through.
    let hall = Face { o: Vec2::new(0.0, 104.0), n: Vec2::NEG_X, t: Vec2::NEG_Y, half: 6.0 };
    for d in [-2.4, 2.28] {
        g.solids.push(hall.block([-5.0, 5.0], [d, d + 0.12], [0.0, 3.2], look.glass, Role::Route));
    }
    g.solids.push(hall.block([-5.0, 5.0], [-2.5, 2.5], [3.2, 3.45], Surface::White, Role::Route));
    for (at, n) in [(-4.7, -hall.t), (4.7, hall.t)] {
        g.way_doors.push(Door { pos: hall.at(at, 0.0, 0.0), normal: Vec3::new(n.x, 0.0, n.y), half_width: 1.9, height: 2.9, kind: DoorKind::Pane });
    }

    // The ways up.
    let mut path = vec![Waypoint::new(LAVA_SPAWN, Leg::Run), Waypoint::new(Vec3::new(0.0, 0.0, 96.0), Leg::Run)];
    let mut gates = vec![LAVA_SPAWN + Vec3::Y * 1.2];
    let mut going = 1.0;
    for (k, way) in WAYS.iter().enumerate() {
        let (y0, y1) = (if k == 0 { 0.0 } else { ROOFS[k - 1] }, ROOFS[k]);
        let half = HALVES[k];
        let face = |side: usize| Face::of(Vec2::ZERO, Vec2::splat(half), side);
        let side = SIDES[k];
        // Up the same face, a tier is climbed back the way the last one came. On a new
        // face it starts at the corner it shares with the old one.
        let turned = k == 0 || SIDES[k - 1] != side;
        let last = path.last().unwrap().pos;
        let mine = face(side);
        let back = if turned { k > 0 && mine.t.dot(face(SIDES[k - 1]).n) > 0.0 } else { going > 0.0 };
        let mine = if back { mine.flip() } else { mine };
        going = if back { -1.0 } else { 1.0 };
        if k > 0 && turned {
            // Which way along the face the runner goes, in the face's own terms.
            going = mine.t.dot(face(side).t);
        }
        let along = if k > 0 && turned { -half } else { Vec2::new(last.x, last.z).dot(mine.t) };

        let up = way_up(&mut g, mine, way, y0, y1, along, &look);
        if turned {
            // Round the terrace to where the climb starts.
            g.around(&mut path, last, up[0].pos, half + RING);
        }
        path.extend(up);
        gates.push(path.last().unwrap().pos + Vec3::Y * 1.2);

        // Opposite, the other kind of climbing; beside, the perches; behind, a poster.
        way_up(&mut g, face(side + 2), other(way), y0, y1, -half, &look);
        perches(&mut g, face(side + 1), y0, y1, &look);
        poster(&mut g, face(side + 3), y0, y1, k + seed as usize % 8);
        corner_ledges(&mut g, half, y0 + (y1 - y0) * 0.5, &look);
        // Rails on the terrace, to vault on the way round.
        if k > 0 && turned {
            for s in [-half * 0.4, half * 0.4] {
                rail(&mut g, face(side), s, [3.8, 6.6], y0, &look);
            }
        }
        g.links.push(Link { kind: LinkKind::Climb, from: k.saturating_sub(1), to: k, path: vec![] });
    }

    // The crown: a marked circle and four masts.
    let top = ROOFS[8];
    g.solids.push(Solid::cylinder(Vec3::new(0.0, top + 0.02, 0.0), 5.0, 0.04, look.accent, Role::Decor));
    g.solids.push(Solid::cylinder(Vec3::new(0.0, top + 0.05, 0.0), 3.6, 0.04, Surface::White, Role::Decor));
    for (x, z) in [(-9.0, -9.0), (9.0, -9.0), (-9.0, 9.0), (9.0, 9.0)] {
        g.solids.push(Solid::block(Vec3::new(x, top + 2.6, z), Vec3::new(0.25, 2.6, 0.25), Surface::Metal, Role::Decor).tinted(0.35));
        g.solids.push(Solid::block(Vec3::new(x, top + 5.3, z), Vec3::splat(0.35), look.trim, Role::Decor));
    }
    path.push(Waypoint::new(Vec3::new(0.0, top, 0.0), Leg::Run));
    gates.push(LAVA_SUMMIT);

    // The towers round about.
    let rings: [(f32, f32, f32, f32, usize); 3] = [(136.0, 160.0, 22.0, 58.0, 16), (186.0, 222.0, 52.0, 128.0, 16), (246.0, 288.0, 102.0, 218.0, 14)];
    let mut taken: Vec<(Vec2, Vec2)> = vec![(Vec2::splat(-104.0), Vec2::new(104.0, 130.0))];
    for (ring, (near, far, low, high, count)) in rings.into_iter().enumerate() {
        for k in 0..count {
            let angle = (k as f32 / count as f32) * std::f32::consts::TAU + r.range(-0.12, 0.12);
            let at = Vec2::new(angle.cos(), angle.sin()) * r.range(near, far);
            let half = Vec2::new(r.range(10.0, 18.0), r.range(10.0, 18.0));
            let (min, max) = (at - half, at + half);
            if min.abs().max(max.abs()).max_element() > LAVA_HALF - 18.0 || taken.iter().any(|(a, b)| min.cmplt(*b).all() && max.cmpgt(*a).all()) {
                continue;
            }
            taken.push((min - 5.0, max + 5.0));
            let roof = r.range(low, high);
            g.building((ring as i32 + 1, k as i32), District::Spire, min, max, roof, look.walls[(ring + k) % 3], r.range(0.65, 0.95));
            g.solids.push(Solid::from_min_max(Vec3::new(min.x - 0.2, roof - 0.9, min.y - 0.2), Vec3::new(max.x + 0.2, roof - 0.55, max.y + 0.2), look.accent, Role::Decor));
            if r.chance(0.6) {
                poster(&mut g, Face::of(at, half, k % 4), (roof - 22.0).max(2.0), roof - 2.0, k);
            }
            if reborn && k % 3 == 0 {
                let size = Vec2::splat(3.2);
                g.solids.push(Solid::from_min_max(Vec3::new(at.x - size.x, roof - 0.18, at.y - size.y), Vec3::new(at.x + size.x, roof + 0.04, at.y + size.y), Surface::Water, Role::Decor));
                pools.push(WaterPool { center: Vec3::new(at.x, roof + 0.02, at.y), half: size, depth: 0.6 });
            }
        }
    }

    let spawns = District::ALL
        .iter()
        .enumerate()
        .map(|(i, &district)| Spawn { pos: LAVA_SPAWN + Vec3::new((i as f32 - 2.5) * 2.2, 0.0, (i % 2) as f32 * 2.0), yaw: 0.0, district })
        .collect();

    let course = Course {
        name: if reborn { "Vera Spire Ascent" } else { "Lava Parkour Summit" },
        blurb: if reborn {
            "Outrun the magma to the summit: swing bars, wallrun canyons, glass corridors and wall climbs."
        } else {
            "Outrun the magma to the summit: wall-climb boosts, billboard wallruns, glass corridors and ledges."
        },
        level: Level::Master,
        kit: Kit::None,
        district: District::Spire,
        gates,
        start_yaw: 0.0,
        path,
    };

    let mut features = Features::new(Vec::new(), Vec::new(), Vec::new()).with_doors(g.way_doors).with_bars(g.bars).with_pools(pools);
    features = features.with_trusses(Vec::new());

    City {
        seed,
        mode,
        is_lava_map: true,
        lava_summit: Some(LAVA_SUMMIT),
        fans: Vec::new(),
        trams: Vec::new(),
        trees: Vec::new(),
        stashes: Vec::new(),
        solids: g.solids,
        features,
        buildings: g.buildings,
        links: g.links,
        courses: vec![course],
        races: Vec::new(),
        missions: Vec::new(),
        stages: Vec::new(),
        spawns,
        interiors: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot::Bot;
    use crate::movement::{PlayerSim, Tuning};

    /// The course only takes the bot up one face of each tier. The other has to be as
    /// climbable: each stands alone here, on its own terrace.
    #[test]
    fn the_far_face_of_every_tier_can_be_climbed_too() {
        let mut failed = Vec::new();
        for mode in [GameMode::Legacy, GameMode::Reborn] {
            let look = Look::of(mode);
            for (k, way) in WAYS.iter().enumerate() {
                let (y0, y1, half) = (if k == 0 { 0.0 } else { ROOFS[k - 1] }, ROOFS[k], HALVES[k]);
                let mut g = Gen::empty(crate::DEFAULT_SEED);
                let terrace = Vec3::new(half + 12.0, y0, half + 12.0);
                g.solids.push(Solid::from_min_max(Vec3::new(-terrace.x, y0 - 1.0, -terrace.z), terrace, Surface::White, Role::Ground));
                g.building((0, 0), District::Spire, Vec2::splat(-half), Vec2::splat(half), y1, Surface::White, 1.0);
                let face = Face::of(Vec2::ZERO, Vec2::splat(half), (SIDES[k] + 2) % 4);
                let path = way_up(&mut g, face, other(way), y0, y1, -half, &look);

                let world = crate::world::BoxWorld::new(&g.solids);
                let features = Features::new(Vec::new(), Vec::new(), Vec::new()).with_doors(g.way_doors);
                let start = path[0].pos - Vec3::new(face.t.x, 0.0, face.t.y) * 2.0;
                let mut p = PlayerSim::new(start, 0.0);
                p.mode = mode;
                let mut bot = Bot::new(path, start);
                for _ in 0..120 * 60 {
                    let input = bot.think(&p, &world, 1.0 / 120.0);
                    p.step(&input, &world, &features, &Tuning::default(), 1.0 / 120.0);
                    if bot.done() {
                        break;
                    }
                }
                if !(bot.done() && p.pos.y > y1 - 0.5) {
                    failed.push(format!("{mode:?} tier {}: stopped at {:.1?} on leg {}/{}", k + 1, p.pos, bot.next, bot.path.len()));
                }
            }
        }
        assert!(failed.is_empty(), "\n{}", failed.join("\n"));
    }
}
