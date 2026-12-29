//! The school: three rows of decks over the south of the city, a lesson on each.

use super::r#gen::Gen;
use super::pieces::Face;
use super::Kit;
use crate::lessons::{Lesson, Stage};
use crate::loadout::{BackGear, LeftGear, Loadout};
use crate::movement::yaw_of;
use crate::tricks::Trick;
use crate::world::{Role, Surface};
use glam::{Vec2, Vec3};

/// Half the width of the decks.
const W: f32 = 3.6;

/// One row, going east over the middle of a street.
struct Row {
    f: Face,
    trim: Surface,
    lessons: Vec<Lesson>,
}

impl Row {
    fn new(z: f32, trim: Surface) -> Self {
        Self { f: Face { o: Vec2::new(-360.0, z), n: Vec2::Y, t: Vec2::X, half: 200.0 }, trim, lessons: Vec::new() }
    }

    /// A deck, with a pillar where nothing is in its way.
    fn deck(&self, g: &mut Gen, a: f32, b: f32, y: f32) {
        g.solids.push(self.f.block([a, b], [-W, W], [y - 0.5, y], Surface::White, Role::Route));
        for d in [-W - 0.02, W - 0.10] {
            g.solids.push(self.f.block([a, b], [d, d + 0.12], [y - 0.52, y + 0.03], self.trim, Role::Decor));
        }
        g.pillar(self.f, a + 1.6, b - 1.6, y - 0.5);
    }

    fn block(&self, g: &mut Gen, s: [f32; 2], d: [f32; 2], y: [f32; 2], surface: Surface) {
        g.solids.push(self.f.block(s, d, y, surface, Role::Route));
    }

    /// Paint on something: a stripe at this height over its near face.
    fn stripe(&self, g: &mut Gen, s: f32, d: [f32; 2], y: f32) {
        g.solids.push(self.f.block([s - 0.03, s], d, [y - 0.12, y + 0.12], self.trim, Role::Decor));
    }

    fn at(&self, s: f32, y: f32) -> Vec3 {
        self.f.at(s, 0.0, y)
    }

    #[allow(clippy::too_many_arguments)]
    fn lesson(&mut self, title: &'static str, say: &'static str, from: Vec3, ring: Vec3, tricks: &'static [Trick], kit: Loadout) {
        self.lessons.push(Lesson { title, say, start: from, yaw: yaw_of(Vec3::X), kit, first: None, tricks, roll: false, ring });
    }
}

fn with(kit: Kit) -> Loadout {
    let mut l = Loadout::default();
    kit.wear(&mut l);
    l
}

impl Gen {
    /// A slim pillar under something at `y`, anywhere between `a` and `b` along it, where
    /// it stands in nobody's way: no wall, no bridge, no cable, no line across a street.
    pub fn pillar(&mut self, f: Face, a: f32, b: f32, y: f32) {
        let free = |s: f32| {
            let c = f.at(s, 0.0, 0.0);
            let (lo, hi) = (Vec3::new(c.x - 1.6, 0.3, c.z - 1.6), Vec3::new(c.x + 1.6, y - 0.1, c.z + 1.6));
            // Crossings of streets are for cars.
            let mid = |v: f32| (v / super::PITCH - (v / super::PITCH).round()).abs() * super::PITCH;
            if mid(c.x) < 10.0 && mid(c.z) < 10.0 {
                return false;
            }
            let clear = self.solids.iter().filter(|s| s.collides()).all(|s| {
                let (p, q) = s.aabb();
                !(p.cmplt(hi).all() && q.cmpgt(lo).all())
            });
            let away = |p: Vec3, q: Vec3| {
                (0..=16).all(|k| {
                    let r = p.lerp(q, k as f32 / 16.0);
                    r.y > y + 1.0 || Vec2::new(r.x - c.x, r.z - c.z).length() > 3.2
                })
            };
            let near = |p: Vec3| Vec2::new(p.x - c.x, p.z - c.z).length() < 60.0;
            clear
                && self.links.iter().filter(|l| near(l.path[0].pos)).all(|l| l.path.windows(2).all(|w| away(w[0].pos, w[1].pos)))
                && self.zips.iter().all(|z| away(z.a, z.b))
        };
        let n = ((b - a) / 0.8).max(1.0) as usize;
        // From the middle outward.
        let spot = (0..=n).map(|k| (a + b) * 0.5 + if k % 2 == 0 { 0.4 } else { -0.4 } * k as f32).filter(|s| (a..=b).contains(s)).find(|s| free(*s));
        if let Some(s) = spot {
            self.solids.push(f.block([s - 1.4, s + 1.4], [-0.45, 0.45], [0.0, y], Surface::Concrete, Role::Building));
        }
    }

    pub fn school(&mut self) {
        let stages = vec![
            Stage { name: "Basics", blurb: "Run, jump off edges, vault two ways, roll and slide", lessons: self.basics() },
            Stage { name: "Legacy Core Tech", blurb: "Climb boosts, dashes, both arms on one wall, downshifts", lessons: self.core() },
            Stage { name: "Gear Mastery", blurb: "Rail, winch, glider and wingsuit, and getting out of a deadly fall", lessons: self.gear() },
        ];
        self.stages = stages;
    }

    fn basics(&mut self) -> Vec<Lesson> {
        let mut r = Row::new(800.0, Surface::RunnerCyan);
        let bare = Loadout::default();
        let y = 66.0;
        r.deck(self, 0.0, 34.0, y);
        r.lesson("Run", "Hold {MoveForward} and look where you want to go. Running is always on; {Walk} walks. Through the ring!", r.at(2.5, y), r.at(20.0, y), &[], bare);
        // Too wide for a plain jump.
        r.deck(self, 43.2, 82.0, y);
        r.lesson(
            "Edge jump",
            "Press {UpMovement} on the very last step of a roof. Edge jumps boost speed cleanly off a run and scale up to 1.75x at dash speed; jumping too early falls short.",
            r.at(23.0, y),
            r.at(53.0, y),
            &[Trick::EdgeJump],
            bare,
        );
        for s in [64.0, 74.0] {
            r.block(self, [s, s + 0.4], [-W, W], [y, y + 0.95], Surface::RunnerOrange);
        }
        r.lesson(
            "Monkey vault",
            "At the rail press {UpMovement}. A Monkey vault carries you up and over. If the vault mode shows Speed, {VaultSwap} switches it.",
            r.at(55.0, y),
            r.at(69.0, y),
            &[Trick::Vault, Trick::MonkeyHop],
            bare,
        );
        r.lesson(
            "Speed vault",
            "Switch to Speed with {VaultSwap}, then press {UpMovement} at the rail. Low and fast: you keep all your speed, and go where you look.",
            r.at(69.5, y),
            r.at(79.0, y),
            &[Trick::SpeedVault],
            bare,
        );
        // Far enough down to hurt, and a wide place to land.
        let low = y - 17.0;
        self.solids.push(r.f.block([84.0, 128.0], [-6.0, 6.0], [low - 0.5, low], Surface::White, Role::Route));
        for d in [-6.02, 5.9] {
            self.solids.push(r.f.block([84.0, 128.0], [d, d + 0.12], [low - 0.52, low + 0.03], r.trim, Role::Decor));
        }
        self.pillar(r.f, 86.0, 126.0, low - 0.5);
        r.lesson(
            "Timed roll",
            "This drop hurts. Press {DownMovement} just before your feet touch: within a tenth of a second it takes the whole fall. The number under the crosshair says how close you were.",
            r.at(77.0, y),
            r.at(105.0, low),
            &[],
            bare,
        );
        r.lessons.last_mut().expect("just added").roll = true;
        r.block(self, [114.0, 117.0], [-6.0, 6.0], [low + 1.12, low + 3.4], Surface::Duct);
        self.solids.push(r.f.block([113.96, 114.0], [-6.0, 6.0], [low + 1.12, low + 1.4], Surface::RunnerYellow, Role::Decor));
        r.lesson(
            "Slide",
            "Hold {DownMovement} at a run to slide under. A slide has stamina: the bar runs down while you slide, and fills again on your feet.",
            r.at(105.5, low),
            r.at(123.0, low),
            &[Trick::Slide],
            bare,
        );
        r.lessons
    }

    fn core(&mut self) -> Vec<Lesson> {
        let mut r = Row::new(700.0, Surface::RunnerRed);
        let bare = Loadout::default();
        let y = 62.0;
        // A shaft: climb, turn, boost, twice.
        r.deck(self, 0.0, 14.0, y);
        let top = y + 11.0;
        r.block(self, [9.4, 10.0], [-W, W], [y + 2.4, top + 1.6], Surface::Concrete);
        r.block(self, [13.3, 30.0], [-W, W], [y - 0.5, top], Surface::Concrete);
        for d in [-1.0f32, 1.0] {
            self.solids.push(r.f.block([9.97, 10.03], [d - 0.12, d + 0.12], [y + 2.6, top + 1.4], Surface::RunnerRed, Role::Decor));
            self.solids.push(r.f.block([13.27, 13.33], [d - 0.12, d + 0.12], [y + 0.4, top - 0.1], Surface::RunnerRed, Role::Decor));
        }
        self.pillar(r.f, 15.0, 28.0, y - 0.5);
        r.lesson(
            "Wall climb boost",
            "Run at the wall and press {UpMovement} to climb. Then turn round with the mouse and press {UpMovement} again: a boost off the wall. The sooner after touching it, the better; the milliseconds are shown. Two of them get you out.",
            r.at(2.5, y),
            r.at(21.0, top),
            &[Trick::Wcb, Trick::DoubleWcb],
            bare,
        );
        // A wall at the back and no run-up.
        r.block(self, [29.4, 30.0], [-W, W], [top, top + 4.2], Surface::Concrete);
        r.stripe(self, 29.4, [-W + 0.4, W - 0.4], top + 1.2);
        self.solids.push(r.f.block([30.0, 30.03], [-W + 0.4, W - 0.4], [top + 1.0, top + 1.3], Surface::RunnerRed, Role::Decor));
        r.deck(self, 30.0, 32.6, top);
        r.deck(self, 39.6, 56.0, top);
        r.lesson(
            "Static long jump",
            "No room to run. With your back to the wall, look across and jump; in the air, right at the wall, press {Charge} and {UpMovement}: it throws you.",
            r.at(31.1, top),
            r.at(44.0, top),
            &[Trick::Slj],
            bare,
        );
        r.block(self, [55.0, 65.0], [W, W + 0.5], [top - 4.0, top + 6.5], Surface::Concrete);
        self.solids.push(r.f.block([55.3, 64.7], [W - 0.03, W], [top + 1.0, top + 1.3], Surface::RunnerRed, Role::Decor));
        r.deck(self, 64.6, 122.0, top);
        r.lesson(
            "Wallrun dash",
            "Jump at the wall on your right and hold {MoveForward} to run along it. Then press {UpMovement} within the first moments: a dash, faster than any run.",
            r.at(46.0, top),
            r.at(84.0, top),
            &[Trick::WallrunDash, Trick::ChargedDash],
            bare,
        );
        // A long wall beside a deck: there and back again.
        r.block(self, [88.0, 116.0], [-W - 0.5, -W], [top, top + 7.0], Surface::Concrete);
        self.solids.push(r.f.block([88.3, 115.7], [-W, -W + 0.03], [top + 1.0, top + 1.3], Surface::RunnerRed, Role::Decor));
        r.lesson(
            "Double wallrun",
            "Run along the wall on your left. Now {Quickturn180}: your other arm takes the wall, and you run back along it. One wall, two runs.",
            r.at(86.5, top),
            r.at(119.0, top),
            &[Trick::DoubleWallrun],
            bare,
        );
        // Down over the side, along the face below, and off its end.
        let low = top - 7.0;
        r.block(self, [122.0, 150.0], [-W, W], [top - 11.0, top], Surface::Concrete);
        self.solids.push(r.f.block([122.3, 149.7], [W, W + 0.03], [top - 2.6, top - 2.3], Surface::RunnerRed, Role::Decor));
        self.pillar(r.f, 126.0, 148.0, top - 11.0);
        self.solids.push(r.f.block([153.0, 182.0], [-W, W + 7.0], [low - 0.5, low], Surface::White, Role::Route));
        self.pillar(r.f, 156.0, 180.0, low - 0.5);
        r.lesson(
            "Dropdown dash",
            "Stand at the right edge, look along it and press {DownMovement}: you slip down the side. Then {Charge} with {UpMovement} to leap along the wall, {UpMovement} to run on it, and {UpMovement} once more, early, to dash.",
            r.at(134.5, top) + Vec3::Z * 2.6,
            r.at(163.0, low) + Vec3::Z * 4.0,
            &[Trick::DropDash, Trick::DropdownDash, Trick::WallrunDash, Trick::ChargedDash, Trick::DownshiftDash],
            bare,
        );
        r.lessons.last_mut().expect("just added").first = Some(Trick::Dropdown);
        let deep = low - 11.0;
        self.solids.push(r.f.block([180.0, 210.0], [-6.0, 6.0], [deep - 0.5, deep], Surface::White, Role::Route));
        self.pillar(r.f, 183.0, 208.0, deep - 0.5);
        r.lesson(
            "Downshift",
            "Jump off the end and press {Crouch} in midair: straight down, at once, without losing your pace. Roll or slide out of it.",
            r.at(166.0, low),
            r.at(202.0, deep),
            &[Trick::Downshift, Trick::Downslam],
            bare,
        );
        r.lessons
    }

    fn gear(&mut self) -> Vec<Lesson> {
        let mut r = Row::new(600.0, Surface::RunnerOrange);
        let y = 66.0;
        r.deck(self, 0.0, 16.0, y);
        r.block(self, [15.0, 26.0], [-W - 0.5, -W], [y - 4.0, y + 7.0], Surface::Concrete);
        self.solids.push(r.f.block([15.3, 25.7], [-W, -W + 0.03], [y + 1.0, y + 1.3], Surface::RunnerOrange, Role::Decor));
        r.deck(self, 30.0, 52.0, y);
        r.lesson(
            "Mag Rail",
            "Jump out close to the wall on your left, look across to the next deck and press {UseLeftArmGear}: the rail throws you off the wall. {UpMovement} right after makes it a dash.",
            r.at(4.0, y),
            r.at(37.0, y),
            &[Trick::MagBounce, Trick::MagDash],
            with(Kit::Rail),
        );
        let top = y + 11.0;
        r.block(self, [50.0, 66.0], [-W, W], [y - 0.5, top], Surface::Concrete);
        r.stripe(self, 50.0, [-W + 0.4, W - 0.4], top - 0.5);
        self.pillar(r.f, 53.0, 64.0, y - 0.5);
        r.lesson(
            "Winch",
            "Too high to climb. Look at the stripe under the edge and tap {UseLeftArmGear}: the cable hauls you up in a straight line. Another tap lets go.",
            r.at(38.0, y),
            r.at(57.0, top),
            &[Trick::Grapple],
            with(Kit::Winch),
        );
        // Something to hook in midair, and too far to jump.
        r.block(self, [82.0, 84.0], [-1.6, 1.6], [top + 4.0, top + 7.4], Surface::RunnerYellow);
        for d in [-1.2, 1.2] {
            self.solids.push(r.f.block([82.96, 83.04], [d - 0.04, d + 0.04], [top + 7.4, top + 20.0], Surface::Metal, Role::Decor));
        }
        self.solids.push(r.f.block([55.0, 104.0], [-0.3, 0.3], [top + 20.0, top + 20.8], Surface::RunnerYellow, Role::Decor));
        for s in [58.0, 101.0] {
            self.solids.push(r.f.block([s - 0.3, s + 0.3], [-0.3, 0.3], [top, top + 20.0], Surface::RunnerYellow, Role::Decor));
        }
        r.deck(self, 92.0, 118.0, top);
        r.lesson(
            "Grapple dash",
            "Jump off the edge, hook the yellow weight with {UseLeftArmGear}, and press {UpMovement} the moment the cable pulls: it lets go and throws you on.",
            r.at(58.5, top),
            r.at(97.0, top),
            &[Trick::GrappleDash, Trick::PropDash],
            with(Kit::Winch),
        );
        let land = top - 17.0;
        self.solids.push(r.f.block([190.0, 232.0], [-7.0, 7.0], [land - 0.5, land], Surface::White, Role::Route));
        self.pillar(r.f, 193.0, 230.0, land - 0.5);
        r.lesson(
            "Glider and charge boost",
            "Jump, then open the wing with {UseBackGear}. Look a little down for pace, up to pull out of a dive. {Charge} pushes it on, dead level. Land on the far deck; {UseBackGear} folds the wing.",
            r.at(106.0, top),
            r.at(212.0, land),
            &[Trick::GlideBoost],
            with(Kit::Glider),
        );
        let suit = Loadout { back: BackGear::Wingsuit, ..Loadout::default() };
        let far = land - 22.0;
        self.solids.push(r.f.block([310.0, 356.0], [-7.0, 7.0], [far - 0.5, far], Surface::White, Role::Route));
        self.pillar(r.f, 313.0, 353.0, far - 0.5);
        r.lesson(
            "Wingsuit",
            "Leap off and press {UseBackGear}. Dive for speed, pull up to spend it on height, and fire yourself on with {Charge}. Pull up before you land: it is as hard as you come in.",
            r.at(222.0, land),
            r.at(332.0, far),
            &[Trick::WingBoost],
            suit,
        );
        // A deadly drop along a wall.
        let high = 104.0;
        self.solids.push(r.f.block([372.0, 384.0], [-W, W], [high - 0.5, high], Surface::White, Role::Route));
        self.pillar(r.f, 373.6, 376.5, high - 0.5);
        self.solids.push(r.f.block([384.0, 436.0], [W, W + 0.6], [high - 44.0, high - 6.0], Surface::Concrete, Role::Route));
        for y in [high - 14.0, high - 24.0, high - 34.0] {
            self.solids.push(r.f.block([384.4, 435.6], [W - 0.03, W], [y, y + 0.3], Surface::RunnerRed, Role::Decor));
        }
        self.solids.push(r.f.block([384.0, 440.0], [-7.0, W], [high - 46.0, high - 45.5], Surface::White, Role::Route));
        self.pillar(r.f, 387.0, 437.0, high - 46.0);
        let both = Loadout { left: LeftGear::Grappler, ..Loadout::default() };
        r.lesson(
            "Out of a deadly fall",
            "Forty-five metres: no roll takes that. Fall, look a little down along the wall, hook it with {UseLeftArmGear}, and press {UpMovement} the moment you reach it. That moment is a fifth of a second. Hit it and you run along the wall unhurt.",
            r.at(374.0, high),
            r.at(430.0, high - 45.5),
            &[Trick::GrappleCancel],
            both,
        );
        r.lessons
    }
}
