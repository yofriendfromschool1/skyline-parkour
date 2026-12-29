//! The time trials: lines over the roofs, up the towers and through the air.
//!
//! Most of them are strung together from crossings that are known to work. The three for
//! gear have sets of their own, hung over streets like the wallrun alley.

use super::r#gen::{Gen, Lane};
use super::pieces::Face;
use super::{Course, District, Kit, Level, Link, LinkKind, Spawn};
use crate::bot::{Leg, Waypoint};
use crate::missions::{Kind, Mission, Rules, Task};
use crate::movement::yaw_of;
use crate::world::{Role, Surface};
use glam::{Vec2, Vec3};
use std::collections::{HashMap, VecDeque};

/// What a line across the roofs is to be.
struct Plan {
    name: &'static str,
    blurb: &'static str,
    level: Level,
    area: &'static [District],
    /// Rough places to come by, in order.
    via: &'static [(f32, f32)],
}

impl Gen {
    fn center_of(&self, b: usize) -> Vec3 {
        let c = self.buildings[b].center();
        Vec3::new(c.x, self.buildings[b].roof, c.y)
    }

    /// Fewest-hops route from a roof to whichever reachable open roof lies
    /// closest to `near`, using only links accepted by `ok`.
    fn route(&self, from: usize, near: Vec2, area: &[District], ok: impl Fn(&Link) -> bool) -> Vec<usize> {
        let mut out: HashMap<usize, Vec<usize>> = HashMap::new();
        for (k, l) in self.links.iter().enumerate() {
            let stays = area.contains(&self.buildings[l.to].district) && self.buildings[l.to].tower.is_none();
            if l.from != l.to && stays && ok(l) {
                out.entry(l.from).or_default().push(k);
            }
        }
        let mut came: HashMap<usize, usize> = HashMap::new();
        let mut order = vec![from];
        let mut q = VecDeque::from([from]);
        while let Some(b) = q.pop_front() {
            for &k in out.get(&b).into_iter().flatten() {
                let n = self.links[k].to;
                if n != from && !came.contains_key(&n) {
                    came.insert(n, k);
                    order.push(n);
                    q.push_back(n);
                }
            }
        }
        let far = |b: usize| self.buildings[b].center().distance(near);
        let mut at = order.into_iter().min_by(|a, b| far(*a).total_cmp(&far(*b))).unwrap_or(from);
        let mut path = vec![];
        while at != from {
            let k = came[&at];
            path.push(k);
            at = self.links[k].from;
        }
        path.reverse();
        path
    }

    /// The nearest roof to the first place that has a way out of the kind asked for, and one
    /// that leads towards the second: some only have a neighbour to go to and come back from.
    fn start_near(&self, via: &[(f32, f32)], area: &[District], ok: &(impl Fn(&Link) -> bool + ?Sized)) -> usize {
        let open = |b: usize| area.contains(&self.buildings[b].district) && self.buildings[b].tower.is_none();
        let far = |b: usize| self.buildings[b].center().distance(Vec2::from(via[0]));
        let mut roofs: Vec<usize> = self.links.iter().filter(|l| l.from != l.to && open(l.from) && open(l.to) && ok(l)).map(|l| l.from).collect();
        roofs.sort_by(|a, b| far(*a).total_cmp(&far(*b)).then(a.cmp(b)));
        roofs.dedup();
        let leads = |b: &usize| via.get(1).is_none_or(|v| !self.route(*b, Vec2::from(*v), area, ok).is_empty());
        roofs.iter().copied().find(leads).or(roofs.first().copied()).expect("a district has crossings")
    }

    /// Links from a roof past a list of places.
    fn tour(&self, start: usize, via: &[(f32, f32)], area: &[District], ok: &impl Fn(&Link) -> bool) -> Vec<usize> {
        let (mut ids, mut at) = (Vec::new(), start);
        for v in via {
            let leg = self.route(at, Vec2::from(*v), area, ok);
            if let Some(&k) = leg.last() {
                at = self.links[k].to;
            }
            ids.extend(leg);
        }
        ids
    }

    /// The line along those links, with a ring on every second roof and the last one.
    fn string(&self, ids: &[usize], path: &mut Vec<Waypoint>, gates: &mut Vec<Vec3>) {
        for (k, &id) in ids.iter().enumerate() {
            let l = &self.links[id];
            let c = self.center_of(l.from);
            path.push(Waypoint::new(c, Leg::Run));
            if k % 2 == 0 {
                gates.push(c);
            }
            path.extend(l.path.iter().copied());
        }
        let Some(&last) = ids.last() else { return };
        let end = self.center_of(self.links[last].to);
        path.push(Waypoint::new(end, Leg::Run));
        gates.push(end);
    }

    /// Course across open roofs through a list of rough targets.
    fn roof_course(&mut self, plan: Plan, ok: impl Fn(&Link) -> bool) {
        let start = self.start_near(plan.via, plan.area, &ok);
        let ids = self.tour(start, &plan.via[1..], plan.area, &ok);
        assert!(!ids.is_empty(), "{}: the start roof has no way out", plan.name);
        let (mut path, mut gates) = (Vec::new(), Vec::new());
        self.string(&ids, &mut path, &mut gates);
        // Start a few steps behind the first gate, in line with the first run.
        let c = self.center_of(start);
        let back = (c - path[1].pos).normalize_or(Vec3::X) * 5.0;
        let begin = c + Vec3::new(back.x, 0.0, back.z);
        self.lanes[start].push(Lane { a: Vec2::new(begin.x, begin.z), b: Vec2::new(c.x, c.z), w: 2.2 });
        path.insert(0, Waypoint::new(begin, Leg::Run));
        let district = self.buildings[start].district;
        self.course(plan.name, plan.blurb, plan.level, Kit::None, district, gates, path);
    }

    /// Put a course on the list, with a spot to start it from.
    #[allow(clippy::too_many_arguments)]
    pub fn course(&mut self, name: &'static str, blurb: &'static str, level: Level, kit: Kit, district: District, gates: Vec<Vec3>, path: Vec<Waypoint>) {
        let start_yaw = yaw_of(gates[0] - path[0].pos);
        self.spawns.push(Spawn { pos: path[0].pos + Vec3::Y * 0.1, yaw: start_yaw, district });
        self.courses.push(Course { name, blurb, level, kit, district, gates, start_yaw, path });
    }

    /// Keep the streets clear over which the sets for gear will hang.
    pub fn reserve_sets(&mut self) {
        self.reserved.push((Vec2::new(488.0, -272.0), Vec2::new(512.0, -98.0)));
        self.reserved.push((Vec2::new(-382.0, -712.0), Vec2::new(-138.0, -688.0)));
    }

    pub fn courses(&mut self) {
        use District::*;
        use LinkKind::*;
        self.roof_course(
            Plan { name: "Beginner Rooftop Sprint", blurb: "Jumps, vaults and one or two climbs", level: Level::Novice, area: &[Starter], via: &[(-22.0, 322.0), (150.0, 350.0), (150.0, 450.0)] },
            |l| matches!(l.kind, Jump | Climb | Bridge),
        );
        self.roof_course(
            Plan { name: "Plaza Loop", blurb: "Once round, nothing higher than a ledge", level: Level::Novice, area: &[Starter], via: &[(-150.0, 640.0), (-60.0, 760.0), (110.0, 760.0), (190.0, 640.0)] },
            |l| matches!(l.kind, Jump | Climb | Bridge | Wallrun),
        );
        self.roof_course(
            Plan { name: "Container Hop", blurb: "Stack to stack along the quay", level: Level::Novice, area: &[Industrial], via: &[(-770.0, -760.0), (-850.0, -560.0), (-770.0, -380.0)] },
            |l| matches!(l.kind, Jump | Climb | Bridge) && l.from != l.to,
        );
        self.roof_course(
            Plan { name: "Crane & Cable Run", blurb: "Booms, ziplines and steel trusses", level: Level::Intermediate, area: &[Industrial], via: &[(-171.0, -129.0), (-371.0, -229.0), (-329.0, -429.0)] },
            |l| !matches!(l.kind, Scaffold | Chimney),
        );
        self.roof_course(
            Plan { name: "Neon Mile", blurb: "Billboards and bridges down the bright side", level: Level::Intermediate, area: &[Midtown], via: &[(650.0, -230.0), (560.0, 60.0), (660.0, 330.0), (560.0, 560.0)] },
            |l| !matches!(l.kind, Scaffold | Pad),
        );
        self.roof_course(
            Plan { name: "Girder Run", blurb: "Over bare floors and steel, right across the site", level: Level::Intermediate, area: &[Construction], via: &[(-370.0, -650.0), (-150.0, -850.0), (-70.0, -650.0)] },
            |l| !matches!(l.kind, Zipline),
        );
        self.roof_course(
            Plan { name: "Neon Heights", blurb: "Every way up there is, between the signs", level: Level::Advanced, area: &[Midtown], via: &[(850.0, 840.0), (760.0, 680.0), (850.0, 560.0)] },
            |l| !matches!(l.kind, Bridge),
        );
        self.roof_course(
            Plan {
                name: "Skyline Marathon",
                blurb: "From the plaza through Midtown and back, a mile and more",
                level: Level::Master,
                area: &[Starter, Midtown],
                via: &[(-250.0, 420.0), (80.0, 640.0), (460.0, 560.0), (760.0, 260.0), (560.0, -60.0), (300.0, 260.0)],
            },
            |_| true,
        );
        self.hook_canyon();
        self.rail_works();
        self.long_glide();
        self.races();
        self.missions();
    }

    /// Lines for several at once, with room for a grid at the start.
    fn races(&mut self) {
        use District::*;
        use LinkKind::*;
        let all = std::mem::take(&mut self.courses);
        let easy = |l: &Link| matches!(l.kind, Jump | Climb | Bridge | Wallrun);
        let most = |l: &Link| !matches!(l.kind, Scaffold | Chimney);
        self.roof_course(Plan { name: "Plaza Dash", blurb: "A short one over brick and gravel", level: Level::Novice, area: &[Starter], via: &[(50.0, 560.0), (-150.0, 540.0), (-190.0, 700.0)] }, easy);
        self.roof_course(Plan { name: "Harbour Sprint", blurb: "Stacks, billboards and a crane or two", level: Level::Novice, area: &[Industrial], via: &[(-750.0, 60.0), (-560.0, -40.0), (-660.0, -240.0)] }, most);
        self.roof_course(Plan { name: "Neon Circuit", blurb: "Down one bright street and up the next", level: Level::Intermediate, area: &[Midtown], via: &[(560.0, 740.0), (760.0, 820.0), (840.0, 620.0), (640.0, 540.0)] }, most);
        self.roof_course(Plan { name: "Steelworks Derby", blurb: "Girders, bare floors and shafts", level: Level::Intermediate, area: &[Construction], via: &[(330.0, -850.0), (150.0, -650.0), (330.0, -640.0)] }, |_| true);
        self.roof_course(Plan { name: "Freight Line", blurb: "The length of the industrial roofs, booms and all", level: Level::Advanced, area: &[Industrial], via: &[(-560.0, -560.0), (-420.0, -360.0), (-560.0, -160.0), (-300.0, 40.0)] }, most);
        self.roof_course(
            Plan { name: "Skyline Grand Prix", blurb: "Two districts, one winner", level: Level::Master, area: &[Starter, Midtown], via: &[(250.0, 760.0), (460.0, 660.0), (660.0, 420.0), (460.0, 200.0), (260.0, 260.0)] },
            most,
        );
        self.races = std::mem::replace(&mut self.courses, all);
        // Side by side behind the first ring: nothing may stand there.
        for c in self.races.clone() {
            let b = (0..self.buildings.len()).find(|&b| {
                let p = Vec2::new(c.gates[0].x, c.gates[0].z);
                p.cmpgt(self.buildings[b].min).all() && p.cmplt(self.buildings[b].max).all()
            });
            if let Some(b) = b {
                let spots: Vec<Vec3> = (0..super::GRID).map(|k| c.grid(k)).collect();
                for p in spots {
                    self.lanes[b].push(Lane { a: Vec2::new(p.x, p.z), b: Vec2::new(p.x, p.z), w: 1.0 });
                }
            }
        }
    }

    fn missions(&mut self) {
        use District::*;
        use LinkKind::*;
        let easy = |l: &Link| matches!(l.kind, Jump | Climb | Bridge);
        let most = |l: &Link| !matches!(l.kind, Scaffold | Chimney);
        let clean = Rules { gearless: true, unhurt: true, off_street: true };
        let free = Rules::default();
        type Say = &'static [&'static str];
        type Row<'a> = (&'static str, &'static str, Kind, Level, &'static [District], &'static [(f32, f32)], &'a dyn Fn(&Link) -> bool, Rules, Say);
        let runs: [Row; 8] = [
            ("Plaza Parcel", "A parcel across the plaza, still warm", Kind::Courier, Level::Novice, &[Starter], &[(150.0, 560.0), (60.0, 660.0), (150.0, 780.0)], &easy, free, &["Pick up the parcel", "Deliver it"]),
            ("Lunch on the Roofs", "Three stops before it gets cold", Kind::Courier, Level::Novice, &[Starter], &[(-250.0, 560.0), (-150.0, 460.0), (-40.0, 540.0), (-150.0, 640.0)], &most, free, &["Collect the bags", "First table", "Second table"]),
            ("Night Freight", "Papers for a ship that will not wait", Kind::Courier, Level::Intermediate, &[Industrial], &[(-350.0, -60.0), (-560.0, -140.0), (-740.0, -240.0)], &most, free, &["Get the papers", "To the harbour master"]),
            ("Midtown Rush", "Four signatures, all at the top of somewhere", Kind::Courier, Level::Advanced, &[Midtown], &[(460.0, -40.0), (660.0, 60.0), (840.0, 180.0), (700.0, 340.0), (560.0, 240.0)], &|_: &Link| true, free, &["Pick up the contract", "First signature", "Second signature", "Back to the office"]),
            ("Warm Hands", "String ten moves together on the way", Kind::Flow, Level::Novice, &[Starter], &[(260.0, 460.0), (150.0, 640.0), (-60.0, 640.0), (-200.0, 560.0)], &most, free, &["10"]),
            ("Bare Hands", "Two roofs over, two back, nothing on your arms", Kind::Purist, Level::Novice, &[Starter], &[(250.0, 560.0), (360.0, 660.0), (250.0, 760.0)], &easy, clean, &["Touch the far roof", "And home"]),
            ("Clean Line", "Across the site without a scratch", Kind::Purist, Level::Intermediate, &[Construction], &[(-250.0, -850.0), (-60.0, -850.0), (-150.0, -640.0)], &|l: &Link| !matches!(l.kind, Zipline), clean, &["Check the north side", "Report at the gate"]),
            ("Nothing but Skill", "Half of Midtown on what you were born with", Kind::Purist, Level::Master, &[Midtown], &[(840.0, -240.0), (640.0, -140.0), (840.0, 60.0), (640.0, 240.0)], &|_: &Link| true, clean, &["The east tower", "The laundry roof", "And out"]),
        ];
        for (name, blurb, kind, level, area, via, ok, rules, say) in runs {
            let start = self.start_near(via, area, ok);
            let (mut path, mut tasks, mut at) = (vec![], vec![], start);
            for (k, v) in via[1..].iter().enumerate() {
                let ids = self.tour(at, &[*v], area, &ok);
                self.string(&ids, &mut path, &mut vec![]);
                at = ids.last().map_or(at, |l| self.links[*l].to);
                if kind != Kind::Flow {
                    tasks.push(Task::Reach(self.center_of(at), say[k.min(say.len() - 1)]));
                }
            }
            if kind == Kind::Flow {
                tasks.push(Task::Chain(say[0].parse().expect("a number")));
            }
            self.mission(name, blurb, kind, level, rules, tasks, path);
        }
        // Up the two towers, along climbs that are there already.
        let spire: Vec<Waypoint> = all_until(&self.courses, "Spire Ascent", super::spire::TIERS[2].1);
        let short: Vec<Waypoint> = all_until(&self.courses, "Spire Ascent", super::spire::TIERS[1].1);
        let site: Vec<Waypoint> = all_until(&self.courses, "Megatower Climb", super::districts::STOREYS[2].1);
        let top: Vec<Waypoint> = self.courses.iter().find(|c| c.name == "Megatower Climb").map(|c| c.path.clone()).unwrap_or_default();
        for (name, blurb, level, path, rules, say) in [
            ("First Terrace", "Forty metres up the Spire, before the lift gets there", Level::Novice, short, free, "Up to the first terrace"),
            ("Site Inspection", "Somebody has to look at the third floor from outside", Level::Advanced, site, free, "Inspect the third floor"),
            ("Beacon Run", "Two terraces of the Spire in one go", Level::Advanced, spire, free, "Up to the second terrace"),
            ("Topping Out", "A flag for the end of the crane, carried by hand", Level::Master, top, clean, "Out to the end of the arm"),
        ] {
            let Some(end) = path.last().map(|w| w.pos) else { continue };
            self.mission(name, blurb, Kind::Ascent, level, rules, vec![Task::Reach(end, say)], path);
        }
        // Combos, on lines that lend themselves to it. Anywhere else will do as well.
        for (name, blurb, level, line, task) in [
            ("Unbroken", "Twelve moves without putting a foot wrong", Level::Intermediate, "Neon Heights", Task::Chain(12)),
            ("Showtime", "They came to see a combo. Give them points", Level::Advanced, "Downtown Wallrun Alley", Task::Score(500)),
            ("Long Breath", "Sixteen moves on the way up the Spire", Level::Master, "Spire Ascent", Task::Chain(16)),
        ] {
            let path = self.courses.iter().find(|c| c.name == line).map(|c| c.path.clone()).unwrap_or_default();
            if !path.is_empty() {
                self.mission(name, blurb, Kind::Flow, level, free, vec![task], path);
            }
        }
        self.missions.sort_by_key(|m| m.level);
    }

    #[allow(clippy::too_many_arguments)]
    fn mission(&mut self, name: &'static str, blurb: &'static str, kind: Kind, level: Level, rules: Rules, tasks: Vec<Task>, path: Vec<Waypoint>) {
        let start = path[0].pos;
        let start_yaw = yaw_of(path[1].pos - start);
        let p = Vec2::new(start.x, start.z);
        let on = (0..self.buildings.len()).find(|&b| p.cmpgt(self.buildings[b].min).all() && p.cmplt(self.buildings[b].max).all());
        let district = on.map_or(District::Spire, |b| self.buildings[b].district);
        if let Some(b) = on {
            self.lanes[b].push(Lane { a: p, b: p, w: 2.6 });
        }
        for t in &tasks {
            if let Task::Reach(at, _) = t {
                let q = Vec2::new(at.x, at.z);
                if let Some(b) = (0..self.buildings.len()).find(|&b| q.cmpgt(self.buildings[b].min).all() && q.cmplt(self.buildings[b].max).all()) {
                    self.lanes[b].push(Lane { a: q, b: q, w: 2.6 });
                }
            }
        }
        self.missions.push(Mission { name, blurb, kind, level, district, start, start_yaw, tasks, rules, path });
    }

    /// Courses that go down one of the long cables, once those hang.
    pub fn cable_courses(&mut self) {
        let any = |l: &Link| !matches!(l.kind, LinkKind::Scaffold | LinkKind::Chimney);
        // Out on the arm of a harbour crane, down its cable, and home over the yard.
        let crane = self.links.iter().position(|l| l.kind == LinkKind::Climb && l.from == l.to && l.path.len() > 6 && self.cable_of(l.from, l.path.last().expect("not empty").pos).is_some());
        if let Some(k) = crane {
            let l = self.links[k].clone();
            let down = self.cable_of(l.from, l.path.last().expect("not empty").pos).expect("just found");
            let (cable, land) = (self.links[down].path.clone(), self.links[down].to);
            let (mut path, mut gates) = (vec![], vec![l.path[2].pos, l.path[6].pos]);
            path.extend(l.path.iter().copied());
            gates.push(cable[0].pos);
            path.extend(cable);
            let at = self.buildings[land].center();
            let ids = self.tour(land, &[(at.x + 60.0, at.y + 130.0)], &[District::Industrial], &any);
            self.string(&ids, &mut path, &mut gates);
            let first = path[0].pos;
            gates.insert(0, first);
            path.insert(0, Waypoint::new(first + Vec3::X * 2.4, Leg::Run));
            self.course("Gantry Line", "Up a harbour crane, out over the water and down its cable", Level::Advanced, Kit::None, District::Industrial, gates, path);
        }
        // From high on the Spire to the plaza.
        let drop = (0..self.links.len())
            .filter(|&k| {
                let l = &self.links[k];
                l.kind == LinkKind::Zipline && l.from == self.spire && self.buildings[l.to].district == District::Starter
            })
            .max_by(|a, b| self.links[*a].path[0].pos.y.total_cmp(&self.links[*b].path[0].pos.y));
        if let Some(k) = drop {
            let l = self.links[k].clone();
            let ahead = (l.path[1].pos - l.path[0].pos).normalize_or(Vec3::Z);
            let mut path = vec![Waypoint::new(l.path[0].pos - ahead * 1.6, Leg::Run)];
            let mut gates = vec![l.path[0].pos + ahead * 0.4];
            path.extend(l.path.iter().copied());
            let at = self.buildings[l.to].center();
            let ids = self.tour(l.to, &[(at.x + 90.0, at.y + 80.0), (at.x - 40.0, at.y + 210.0)], &[District::Starter], &any);
            self.string(&ids, &mut path, &mut gates);
            self.course("The Long Way Down", "Off the Spire by cable, then keep the pace", Level::Intermediate, Kit::None, District::Spire, gates, path);
        }
    }

    /// The long cable that starts near a point on somebody's roof.
    fn cable_of(&self, owner: usize, near: Vec3) -> Option<usize> {
        (0..self.links.len()).find(|&k| self.links[k].kind == LinkKind::Zipline && self.links[k].from == owner && self.links[k].path[0].pos.distance(near) < 9.0)
    }

    /// A deck of a hanging set, on a slim pillar between the lanes of the street below.
    fn deck(&mut self, f: Face, a: f32, b: f32, y: f32, wide: f32, trim: Surface) {
        self.solids.push(f.block([a, b], [-wide, wide], [y - 0.5, y], Surface::White, Role::Route));
        for d in [-wide - 0.02, wide - 0.10] {
            self.solids.push(f.block([a, b], [d, d + 0.12], [y - 0.52, y + 0.03], trim, Role::Decor));
        }
        let mid = (a + b) * 0.5;
        self.solids.push(f.block([mid - 1.4, mid + 1.4], [-0.45, 0.45], [0.0, y - 0.5], Surface::Concrete, Role::Building));
    }

    /// Up a canyon of blocks nobody can climb by hand, on the winch.
    fn hook_canyon(&mut self) {
        let f = Face { o: Vec2::new(500.0, -258.0), n: Vec2::X, t: Vec2::Y, half: 100.0 };
        const W: f32 = 3.0;
        let y = 60.0;
        let wp = |s: f32, y: f32, l: Leg| Waypoint::new(f.at(s, 0.0, y), l);
        let trim = Surface::RunnerCyan;
        // A block with a face to hook: its near edge, how long it is, its top, how deep.
        let block = |g: &mut Gen, s: f32, long: f32, top: f32, deep: f32| {
            g.solids.push(f.block([s, s + long], [-W, W], [top - deep, top], Surface::Concrete, Role::Route));
            g.solids.push(f.block([s - 0.03, s], [-W + 0.3, W - 0.3], [top - 0.75, top - 0.45], trim, Role::Decor));
            for d in [-1.2, 1.2] {
                g.solids.push(f.block([s - 0.02, s], [d - 0.1, d + 0.1], [top - deep + 0.4, top - 0.9], Surface::RunnerRed, Role::Decor));
            }
            if top - deep > 4.0 {
                let mid = s + long * 0.5;
                g.solids.push(f.block([mid - 1.4, mid + 1.4], [-0.45, 0.45], [0.0, top - deep], Surface::Concrete, Role::Building));
            }
        };
        // Just under the edge of the block at `s`.
        let hold = |s: f32, top: f32| f.at(s, 0.0, top - 0.3);
        self.deck(f, 0.0, 14.0, y, W, trim);
        let mut path = vec![wp(1.5, y, Leg::Run), wp(4.0, y, Leg::Run)];
        let mut gates = vec![f.at(4.0, 0.0, y)];
        // 1: across, and up a little.
        let a = y + 7.0;
        block(self, 26.0, 12.0, a, 6.0);
        path.push(wp(28.5, a, Leg::Hook(hold(26.0, a))));
        gates.push(f.at(31.0, 0.0, a));
        // 2: straight up a face, from its foot.
        let b = a + 11.0;
        block(self, 42.0, 12.0, b, 14.0);
        path.push(wp(35.5, a, Leg::Run));
        path.push(wp(44.0, b, Leg::Hook(hold(42.0, b))));
        gates.push(f.at(48.0, 0.0, b));
        // 3: under a hanging weight and through to the other side.
        let c = b + 3.0;
        self.solids.push(f.block([66.0, 68.0], [-1.6, 1.6], [c + 5.0, c + 8.6], Surface::RunnerYellow, Role::Route));
        self.solids.push(f.block([65.96, 68.04], [-1.64, 1.64], [c + 6.4, c + 7.0], Surface::Cloth, Role::Decor).tinted(0.01));
        for d in [-1.2, 1.2] {
            self.solids.push(f.block([66.96, 67.04], [d - 0.04, d + 0.04], [c + 8.6, c + 26.0], Surface::Metal, Role::Decor));
        }
        self.solids.push(f.block([40.0, 97.0], [-0.35, 0.35], [c + 26.0, c + 27.0], Surface::RunnerYellow, Role::Decor));
        for s in [44.0, 93.0] {
            self.solids.push(f.block([s - 0.35, s + 0.35], [-0.35, 0.35], [b + 0.0, c + 26.0], Surface::RunnerYellow, Role::Decor));
        }
        self.deck(f, 76.0, 92.0, b, W, trim);
        path.push(wp(51.0, b, Leg::Run));
        path.push(wp(81.0, b, Leg::Hook(f.at(66.0, 0.0, c + 5.8))));
        gates.push(f.at(83.0, 0.0, b));
        // 4: two faces, one above the other.
        let d = b + 11.5;
        block(self, 95.0, 9.0, d, 14.0);
        path.push(wp(88.5, b, Leg::Run));
        path.push(wp(97.0, d, Leg::Hook(hold(95.0, d))));
        gates.push(f.at(98.0, 0.0, d));
        let e = d + 11.5;
        block(self, 107.0, 12.0, e, 14.0);
        path.push(wp(100.5, d, Leg::Run));
        path.push(wp(109.0, e, Leg::Hook(hold(107.0, e))));
        // 5: down to the end, a long jump away.
        self.deck(f, 126.0, 144.0, e - 3.0, W, trim);
        path.push(wp(116.0, e, Leg::Run));
        path.push(wp(130.0, e - 3.0, Leg::Jump));
        path.push(wp(138.0, e - 3.0, Leg::Run));
        gates.push(f.at(138.0, 0.0, e - 3.0));
        self.high_points.push((f.at(141.5, 0.0, e - 3.0), usize::MAX));
        self.course("Hookshot Canyon", "Faces too tall for hands: winch, haul, over the top", Level::Advanced, Kit::Winch, District::Midtown, gates, path);
    }

    /// Dead level along walls no bare hand holds that long, and up cables the wrong way.
    fn rail_works(&mut self) {
        let f = Face { o: Vec2::new(-370.0, -700.0), n: Vec2::Y, t: Vec2::X, half: 160.0 };
        const W: f32 = 2.8;
        let y = 62.0;
        let trim = Surface::RunnerOrange;
        let wp = |s: f32, d: f32, y: f32, l: Leg| Waypoint::new(f.at(s, d, y), l);
        let wall = |g: &mut Gen, a: f32, b: f32, side: f32, y: f32| {
            let d = if side > 0.0 { [W, W + 0.5] } else { [-W - 0.5, -W] };
            g.solids.push(f.block([a, b], d, [y - 4.0, y + 6.5], Surface::Concrete, Role::Route));
            let face = if side > 0.0 { [W - 0.03, W] } else { [-W, -W + 0.03] };
            g.solids.push(f.block([a + 0.3, b - 0.3], face, [y + 1.1, y + 1.35], Surface::RunnerRed, Role::Decor));
            g.solids.push(f.block([a + 0.3, b - 0.3], face, [y + 5.4, y + 5.5], Surface::NeonAmber, Role::Decor));
            // Steel that holds it, from below.
            let mid = (a + b) * 0.5;
            for s in [a + 2.0, mid, b - 2.0] {
                g.solids.push(f.block([s - 0.12, s + 0.12], if side > 0.0 { [W + 0.5, W + 0.75] } else { [-W - 0.75, -W - 0.5] }, [y - 5.0, y + 6.5], Surface::RunnerOrange, Role::Decor));
            }
            g.solids.push(f.block([mid - 1.4, mid + 1.4], [-0.45, 0.45], [0.0, y - 5.0], Surface::Concrete, Role::Building));
            g.solids.push(f.block([a + 1.0, b - 1.0], [-W - 0.6, W + 0.6], [y - 5.0, y - 4.4], Surface::Metal, Role::Route));
        };
        self.deck(f, 0.0, 14.0, y, W, trim);
        let mut path = vec![wp(1.5, 0.0, y, Leg::Run), wp(4.0, 0.0, y, Leg::Run)];
        let mut gates = vec![f.at(4.0, 0.0, y)];
        // 1: one wall on the left.
        wall(self, 13.0, 38.0, -1.0, y);
        path.push(wp(10.5, -1.6, y, Leg::Run));
        path.push(wp(42.0, -0.4, y, Leg::Wallrun(-1.0)));
        self.deck(f, 37.0, 54.0, y, W, trim);
        gates.push(f.at(44.0, 0.0, y));
        // 2: up a cable.
        let up = |g: &mut Gen, s0: f32, y0: f32, s1: f32, y1: f32| {
            let (a, b) = (f.at(s1, 0.0, y1 + 2.9), f.at(s0, 0.0, y0 + 2.9));
            g.zips.push(crate::world::Zipline { a, b });
            for (s, y) in [(s0, y0), (s1, y1)] {
                for d in [-1.25, 1.25] {
                    g.solids.push(f.block([s - 0.07, s + 0.07], [d - 0.07, d + 0.07], [y, y + 2.95], Surface::RunnerYellow, Role::Decor));
                }
                g.solids.push(f.block([s - 0.08, s + 0.08], [-1.32, 1.32], [y + 2.9, y + 3.06], Surface::RunnerYellow, Role::Decor));
            }
        };
        let z = y + 13.0;
        up(self, 51.0, y, 96.0, z);
        path.push(wp(46.0, 0.0, y, Leg::Run));
        path.push(wp(51.0, 0.0, y, Leg::Zip));
        self.deck(f, 94.4, 112.0, z, W, trim);
        path.push(wp(99.0, 0.0, z, Leg::Land));
        gates.push(f.at(101.0, 0.0, z));
        // 3: the other hand, and further.
        wall(self, 111.0, 138.0, 1.0, z);
        path.push(wp(108.0, 1.6, z, Leg::Run));
        path.push(wp(142.0, 0.4, z, Leg::Wallrun(1.0)));
        self.deck(f, 137.0, 154.0, z, W, trim);
        gates.push(f.at(144.0, 0.0, z));
        // 4: up once more, to the end.
        let e = z + 14.0;
        up(self, 151.0, z, 198.0, e);
        path.push(wp(146.0, 0.0, z, Leg::Run));
        path.push(wp(151.0, 0.0, z, Leg::Zip));
        self.deck(f, 196.4, 214.0, e, W, trim);
        path.push(wp(201.0, 0.0, e, Leg::Land));
        path.push(wp(207.0, 0.0, e, Leg::Run));
        gates.push(f.at(207.0, 0.0, e));
        self.high_points.push((f.at(211.5, 0.0, e), usize::MAX));
        self.course("Rail Works", "Level along long walls, and up the cables", Level::Advanced, Kit::Rail, District::Construction, gates, path);
    }

    /// Off a terrace of the Spire under a wing, through rings in the air.
    fn long_glide(&mut self) {
        let (half, y) = super::spire::TIERS[1];
        let from = Vec3::new(-half, y, 0.0);
        // A long shed out west to come down on: there is a lot of pace to lose.
        let shed = |b: &usize| {
            let bl = &self.buildings[*b];
            let far = from.x - bl.max.x;
            bl.district == District::Industrial && bl.max.x - bl.min.x > 60.0 && (bl.center() - Vec2::new(-250.0, -71.0)).length() < 9.0 && (from.y - bl.roof) / far < 0.35
        };
        let land = (0..self.buildings.len()).find(shed).expect("that block is always built for it");
        let start = Vec3::new(-half + 5.6, y, 5.0);
        let mut path = vec![Waypoint::new(start, Leg::Run), Waypoint::new(start - Vec3::X * 2.0, Leg::Run)];
        let mut gates = vec![start - Vec3::X * 2.0];
        let c = self.center_of(land);
        let near = Vec3::new(self.buildings[land].max.x - 16.0, c.y, c.z);
        for (k, side) in [(0.24, 13.0), (0.50, -13.0), (0.76, 9.0)] {
            let p = from.lerp(near + Vec3::Y * 3.0, k) + Vec3::Z * side;
            path.push(Waypoint::new(p, Leg::Glide));
            gates.push(p);
        }
        path.push(Waypoint::new(near, Leg::Land));
        path.push(Waypoint::new(c, Leg::Run));
        self.lanes[land].push(Lane { a: Vec2::new(near.x + 12.0, c.z), b: Vec2::new(c.x - 10.0, c.z), w: 3.0 });
        let ids = self.tour(land, &[(c.x - 30.0, c.z + 110.0), (c.x - 130.0, c.z + 60.0)], &[District::Industrial], &|l: &Link| matches!(l.kind, LinkKind::Jump | LinkKind::Climb | LinkKind::Bridge));
        self.string(&ids, &mut path, &mut gates);
        self.course("Skyglide", "Off the Spire on a wing, through the rings, and run it out", Level::Master, Kit::Glider, District::Spire, gates, path);
    }
}

/// The line of a course up to where it first stands on something this high.
fn all_until(courses: &[Course], name: &str, y: f32) -> Vec<Waypoint> {
    let Some(c) = courses.iter().find(|c| c.name == name) else { return vec![] };
    let end = c.path.iter().position(|w| (w.pos.y - y).abs() < 0.2).map_or(c.path.len(), |k| (k + 2).min(c.path.len()));
    c.path[..end].to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::city::City;

    #[test]
    fn there_is_something_for_everybody() {
        let c = City::generate(crate::DEFAULT_SEED);
        for l in Level::ALL {
            let n = c.courses.iter().filter(|c| c.level == l).count();
            assert!(n >= 2, "{} {} courses", n, l.name());
        }
        for d in District::ALL {
            assert!(c.courses.iter().any(|c| c.district == d), "nothing starts in {}", d.name());
        }
        assert!(c.courses.len() >= 14 && c.courses.iter().filter(|c| c.kit != Kit::None).count() == 3);
        let mut names: Vec<_> = c.courses.iter().map(|c| c.name).collect();
        names.dedup();
        assert_eq!(names.len(), c.courses.len());
        // Sorted from easy to hard.
        assert!(c.courses.windows(2).all(|w| w[0].level <= w[1].level));
        assert_eq!(c.courses[0].name, "Beginner Rooftop Sprint");
    }
}
