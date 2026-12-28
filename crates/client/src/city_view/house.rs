//! Houses with rooms in them. From the street a house is its walls, with panes that only
//! make up what is behind them; from nearby the panes are glass, and behind it are the rooms
//! there really are. Light in there does not come from any lamp of the engine: how much sky
//! and how much lamplight reaches each spot is worked out once, in the background, and
//! stays with the walls.

use super::*;
use shared::city::Rooms;
use shared::world::{Capsule, CollisionWorld, Part};

/// What the outer walls of a house are clad with; the number goes to the shader.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Clad {
    Concrete,
    Brick,
    Metal,
    Glass,
    Raw,
}

/// One house, and all that belongs to it.
pub struct House {
    pub hull: Solid,
    /// Number of the hull among the solids: what is random about the house goes by it.
    index: usize,
    shell: Vec<Listed>,
    inside: Vec<Listed>,
    /// Openings that doors close: middle, half size, and which way is out.
    doors: Vec<(Vec3, Vec3)>,
    floors: Vec<(f32, Rooms)>,
    lamps: Vec<(Vec3, f32, f32)>,
}

use super::cells::Listed;

/// The houses of a city, each with what is in it.
pub fn houses(city: &City) -> Vec<House> {
    let mut all: Vec<House> = city
        .interiors
        .iter()
        .map(|i| House {
            hull: city.solids[i.hull],
            index: i.hull,
            shell: vec![],
            inside: vec![],
            doors: i
                .entries
                .iter()
                .chain(&i.panes)
                .map(|d| city.features.doors[*d].leaf())
                .map(|l| (l.center, l.half))
                .collect(),
            floors: i.floors.clone(),
            lamps: i.lamps.iter().map(|l| (l.pos, l.cool, l.reach)).collect(),
        })
        .collect();
    for (n, s) in city.solids.iter().enumerate() {
        match s.part {
            Part::Shell(k) => all[k as usize].shell.push((*s, n)),
            Part::Inside(k) => all[k as usize].inside.push((*s, n)),
            _ => {}
        }
    }
    all
}

impl House {
    fn clad(&self) -> Clad {
        match self.hull.surface {
            Surface::FacadeBrick => Clad::Brick,
            Surface::FacadePanel => Clad::Metal,
            Surface::FacadeGlass => Clad::Glass,
            Surface::FacadeFrame => Clad::Raw,
            _ => Clad::Concrete,
        }
    }

    /// On this side of the house, whether something at `v` is on the outside of it.
    fn outer(&self, axis: usize, sign: f32, v: f32) -> bool {
        (self.hull.center[axis] + sign * self.hull.half[axis] - v).abs() < 3e-3
    }

    /// Everything seen from the street: walls, roof, and made-up rooms behind every pane.
    pub fn plain(&self) -> BTreeMap<Key, Batch> {
        let mut b = BTreeMap::new();
        let (lo, hi) = self.hull.aabb();
        for (s, i) in &self.shell {
            if s.surface == self.hull.surface {
                self.wall(&mut b, s);
            } else if s.surface == Surface::Pane {
                self.vista(&mut b, s.center, s.half);
                let (a, z) = s.aabb();
                if a.x > hi.x || z.x < lo.x || a.z > hi.z || z.z < lo.z {
                    // A bridge has nothing behind its glass but the other side of the street.
                    emit(&mut b, s, *i, Grade::Fine);
                }
            } else {
                // Frames, canopies, a bridge: whatever shows outside.
                let (a, z) = s.aabb();
                if a.x < lo.x + 0.08 || a.z < lo.z + 0.08 || z.x > hi.x - 0.08 || z.z > hi.z - 0.08 {
                    emit(&mut b, s, *i, Grade::Plain);
                }
            }
        }
        for (c, h) in &self.doors {
            self.vista(&mut b, *c, *h);
        }
        self.trim(&mut b);
        b
    }

    /// The same house up close, with its rooms. Everything that is indoors knows how much
    /// light gets to it.
    pub fn fine(&self) -> (BTreeMap<Look, Batch>, BTreeMap<Look, (Batch, Vec<[f32; 2]>)>) {
        let (mut out, mut rooms) = (BTreeMap::new(), BTreeMap::new());
        for (s, i) in &self.shell {
            if s.surface == self.hull.surface {
                self.wall(&mut out, s);
            } else {
                emit(if self.indoors(s) { &mut rooms } else { &mut out }, s, *i, Grade::Fine);
            }
        }
        self.trim(&mut out);
        for (s, i) in &self.inside {
            emit(&mut rooms, s, *i, Grade::Fine);
        }
        let one = |b: BTreeMap<Key, Batch>| {
            let mut all: BTreeMap<Look, Batch> = BTreeMap::new();
            for ((_, _, _, look), b) in b {
                all.entry(look).or_default().append(b);
            }
            all
        };
        let light = Light::of(self);
        let mut lit = BTreeMap::new();
        let mut plain = one(out);
        let mut work: Vec<(Look, Batch)> = vec![];
        for (look, b) in one(rooms) {
            if look.outdoor() { work.push((look, b.split(1.9))) } else { plain.entry(look).or_default().append(b) }
        }
        // On a few cores: whoever runs this way is here in a second or two.
        let shares: Vec<Vec<[f32; 2]>> = work.iter().map(|(_, b)| light.on(b, 5)).collect();
        for ((look, b), s) in work.into_iter().zip(shares) {
            lit.insert(look, (b, s));
        }
        (plain, lit)
    }

    fn indoors(&self, s: &Solid) -> bool {
        let (lo, hi) = self.hull.aabb();
        s.center.cmpgt(lo + Vec3::new(0.06, -1.0, 0.06)).all() && s.center.cmplt(hi - Vec3::new(0.06, 0.0, 0.06)).all() && s.surface != Surface::Pane
    }

    /// What throws shadows: all of it but the glass.
    pub fn shades(&self) -> Vec<Listed> {
        self.shell.iter().chain(&self.inside).filter(|(s, _)| s.surface != Surface::Pane && s.half.max_element() > 0.2).copied().collect()
    }

    pub fn whole(&self) -> Vec<Listed> {
        vec![(self.hull, self.index)]
    }

    /// For rays: the same as from nearby, with nothing tiny. Glass is nothing to them.
    pub fn rays(&self, b: &mut BTreeMap<Key, Batch>) {
        for (s, i) in self.shell.iter().chain(&self.inside) {
            // Handrails, leaves, keyboards: too little to matter to light, and most of what
            // there is in a house.
            let h = s.half;
            let middle = h.element_sum() - h.max_element() - h.min_element();
            let small = s.role == Role::Decor && (middle < 0.10 || h.max_element() < 0.45);
            if s.surface == self.hull.surface {
                self.wall(b, s);
            } else if s.surface == Surface::Lamp || !small && s.role != Role::Hidden {
                emit(b, s, *i, Grade::Ray);
            }
        }
    }

    /// Key of anything that belongs to the house as a whole.
    fn key(&self, look: Look) -> Key {
        (0, 0, Layer::Main, look)
    }

    /// A piece of outer wall or of the roof. What faces the street is clad, what faces an
    /// opening is plain, and what is against a room is never seen.
    fn wall(&self, batches: &mut BTreeMap<Key, Batch>, s: &Solid) {
        let mut r = Rng::new(self.index as u64 ^ 0x00FA_CADE);
        let own = r.below(32) as u8;
        let code = (self.clad() as u8) << 5 | own;
        let tone = match self.clad() {
            Clad::Concrete => [Vec3::new(0.47, 0.465, 0.45), Vec3::new(0.38, 0.375, 0.37), Vec3::new(0.53, 0.50, 0.455)][own as usize % 3],
            Clad::Brick => [Vec3::new(0.36, 0.155, 0.105), Vec3::new(0.25, 0.125, 0.095), Vec3::new(0.42, 0.29, 0.20)][own as usize % 3],
            Clad::Metal => [Vec3::new(0.36, 0.375, 0.39), Vec3::new(0.16, 0.17, 0.185), Vec3::new(0.50, 0.49, 0.47)][own as usize % 3],
            Clad::Glass => [Vec3::new(0.030, 0.045, 0.055), Vec3::new(0.022, 0.040, 0.042), Vec3::new(0.040, 0.038, 0.036)][own as usize % 3],
            Clad::Raw => Vec3::new(0.40, 0.395, 0.38),
        };
        let thin = (0..3).min_by(|a, b| s.half[*a].total_cmp(&s.half[*b])).unwrap_or(0);
        for axis in 0..3 {
            for sign in [-1.0f32, 1.0] {
                let face = s.center[axis] + sign * s.half[axis];
                let outer = self.outer(axis, sign, face);
                if !outer && axis == thin || axis == 1 && sign < 0.0 && face < 0.5 {
                    continue;
                }
                let mut n = Vec3::ZERO;
                n[axis] = sign;
                let (ua, va) = if axis == 0 { (Vec3::Z, Vec3::Y) } else if axis == 1 { (Vec3::X, Vec3::Z) } else { (Vec3::X, Vec3::Y) };
                let c = s.center + n * s.half;
                let (hu, hv) = (ua * s.half, va * s.half);
                let mut p = [c - hu - hv, c + hu - hv, c + hu + hv, c - hu + hv];
                if (p[1] - p[0]).cross(p[2] - p[0]).dot(n) < 0.0 {
                    p.swap(1, 3);
                }
                let (look, color, alpha) = if outer && axis == 1 {
                    let l = if self.hull.tint > 0.45 { Look::RoofLight } else { Look::RoofDark };
                    (l, Vec3::ONE, laid(l, self.index as u64))
                } else if outer {
                    (Look::Clad, tone, code)
                } else {
                    (Look::Paint, Vec3::splat(0.42), 255)
                };
                let scale = scale_of(look);
                let b = batches.entry(self.key(look)).or_default();
                b.quad(p, n, (ua, -va), p.map(|q| Vec2::new(q.dot(ua), -q.dot(va)) / scale), color);
                b.col.iter_mut().rev().take(4).for_each(|c| c[3] = alpha as f32 / 255.0);
            }
        }
    }

    /// A pane as seen from far off: the shader makes up a room for every bay of it. It is
    /// told metres from the upper left corner, the lamps of that floor, and a number.
    fn vista(&self, batches: &mut BTreeMap<Key, Batch>, c: Vec3, half: Vec3) {
        let axis = if half.x < half.z { 0 } else { 2 };
        let sign = (c[axis] - self.hull.center[axis]).signum();
        let face = self.hull.center[axis] + sign * self.hull.half[axis];
        if (c[axis] + sign * half[axis] - face).abs() > 0.08 {
            return;
        }
        let mut n = Vec3::ZERO;
        n[axis] = sign;
        let right = Vec3::Y.cross(n);
        let wide = half[2 - axis];
        let mut at = c;
        at[axis] = face - sign * 0.004;
        let p = [at - right * wide - Vec3::Y * half.y, at + right * wide - Vec3::Y * half.y, at + right * wide + Vec3::Y * half.y, at - right * wide + Vec3::Y * half.y];
        let k = self.floors.iter().rposition(|f| f.0 < c.y + half.y).unwrap_or(0);
        let cool = self.lamps.iter().filter(|l| l.0.y > self.floors[k].0).map(|l| l.1).next().unwrap_or(0.4);
        let head = self.floors.get(k + 1).map_or(self.hull.top(), |f| f.0) - 0.32;
        // Down from the ceiling, not from the head of the window: that is where lamps are.
        let (top, low) = (head - c.y - half.y, head - c.y + half.y);
        let uv = [Vec2::new(0.0, low), Vec2::new(wide * 2.0, low), Vec2::new(wide * 2.0, top), Vec2::new(0.0, top)];
        let b = batches.entry(self.key(Look::Vista)).or_default();
        b.quad(p, n, (right, Vec3::NEG_Y), uv, lamp_color(cool));
        let mut r = Rng::new(self.index as u64 * 31 + k as u64);
        let code = r.below(255) as f32 / 255.0;
        b.col.iter_mut().rev().take(4).for_each(|c| c[3] = code);
    }

    /// Bands where the floors are, posts at the corners, and a coping: what gives a wall
    /// some depth. No thicker than a hand.
    fn trim(&self, batches: &mut BTreeMap<Key, Batch>) {
        let clad = self.clad();
        let (stuff, shade) = match clad {
            Clad::Glass => (Look::Steel, 0.13),
            Clad::Metal => (Look::Steel, 0.22),
            Clad::Brick => (Look::Paint, 0.50),
            Clad::Raw => (Look::Paint, 0.34),
            Clad::Concrete => (Look::Paint, 0.40),
        };
        let h = &self.hull;
        let mut bar = |c: Vec3, half: Vec3, look: Look, shade: f32| {
            let s = Solid::block(c, half, Surface::Concrete, Role::Decor);
            let mut own = BTreeMap::new();
            emit(&mut own, &s, 0, Grade::Plain);
            for (_, mut b) in own {
                b.col.iter_mut().for_each(|c| *c = [shade, shade, shade, 1.0]);
                batches.entry(self.key(look)).or_default().append(b);
            }
        };
        for (axis, sign) in [(0, -1.0f32), (0, 1.0), (2, -1.0), (2, 1.0)] {
            let along = 2 - axis;
            let at = |a: f32, y: f32, deep: f32| {
                let mut p = h.center;
                p[axis] += sign * (h.half[axis] + deep);
                p[along] += a;
                p.y = y;
                p
            };
            let size = |a: f32, y: f32, deep: f32| {
                let mut v = Vec3::splat(deep);
                (v[along], v.y) = (a, y);
                v
            };
            for (y, _) in self.floors.iter().skip(1) {
                bar(at(0.0, y - 0.18, 0.030), size(h.half[along] + 0.06, 0.13, 0.030), stuff, shade);
            }
            bar(at(0.0, h.top() - 0.17, 0.037), size(h.half[along] + 0.074, 0.12, 0.037), Look::Paint, 0.46);
            if matches!(clad, Clad::Concrete | Clad::Brick) {
                for e in [-1.0f32, 1.0] {
                    bar(at(e * (h.half[along] - 0.30), h.center.y, 0.020), size(0.32, h.half.y - 0.32, 0.020), stuff, shade * 0.94);
                }
            }
        }
    }
}

/// Colour of a lamp, warm to cool.
pub fn lamp_color(cool: f32) -> Vec3 {
    Vec3::new(1.0, 0.78, 0.55).lerp(Vec3::new(0.86, 0.94, 1.0), cool)
}

impl Batch {
    /// Large quads in pieces no longer than `most`, so that light can change across them.
    fn split(self, most: f32) -> Batch {
        let mut out = Batch::default();
        let mut k = 0;
        while k < self.idx.len() {
            let i = &self.idx[k..];
            let f = i[0];
            let quad = i.len() >= 6 && i[..6] == [f, f + 1, f + 2, f, f + 2, f + 3];
            let take = |out: &mut Batch, v: u32| {
                let v = v as usize;
                out.pos.push(self.pos[v]);
                out.nor.push(self.nor[v]);
                out.tan.push(self.tan[v]);
                out.uv.push(self.uv[v]);
                out.col.push(self.col[v]);
            };
            if !quad {
                let first = out.pos.len() as u32;
                (0..3).for_each(|c| take(&mut out, i[c]));
                out.idx.extend([first, first + 1, first + 2]);
                k += 3;
                continue;
            }
            k += 6;
            let p = [0, 1, 2, 3].map(|c| Vec3::from(self.pos[f as usize + c]));
            let t = [0, 1, 2, 3].map(|c| Vec2::from(self.uv[f as usize + c]));
            let pieces = |d: f32| (d / most).ceil().clamp(1.0, 40.0) as u32;
            let (n, m) = (pieces(p[0].distance(p[1])), pieces(p[0].distance(p[3])));
            let first = out.pos.len() as u32;
            for y in 0..=m {
                for x in 0..=n {
                    let (a, b) = (x as f32 / n as f32, y as f32 / m as f32);
                    take(&mut out, f);
                    let last = out.pos.len() - 1;
                    out.pos[last] = p[0].lerp(p[1], a).lerp(p[3].lerp(p[2], a), b).to_array();
                    out.uv[last] = t[0].lerp(t[1], a).lerp(t[3].lerp(t[2], a), b).to_array();
                }
            }
            for y in 0..m {
                for x in 0..n {
                    let q = first + y * (n + 1) + x;
                    out.idx.extend([q, q + 1, q + n + 2, q, q + n + 2, q + n + 1]);
                }
            }
        }
        out
    }
}

/// Where light comes from in a house, and what is in its way.
struct Light {
    world: BoxWorld,
    lamps: Vec<(Vec3, f32, f32)>,
    /// Lamps by square of eight metres.
    near: std::collections::HashMap<(i32, i32, i32), Vec<usize>>,
    ways: Vec<Vec3>,
}

const PATCH: f32 = 8.0;

impl Light {
    fn of(h: &House) -> Self {
        let solid: Vec<Solid> = h.shell.iter().chain(&h.inside).map(|s| s.0).filter(|s| s.collides() && s.role != Role::Hidden && s.surface != Surface::Pane && s.half.max_element() > 0.25).collect();
        let mut near: std::collections::HashMap<_, Vec<usize>> = default();
        let cell = |v: Vec3| (v / PATCH).floor().as_ivec3();
        for (i, l) in h.lamps.iter().enumerate() {
            let (a, z) = (cell(l.0 - Vec3::new(l.2, l.2, l.2)), cell(l.0 + Vec3::new(l.2, 0.5, l.2)));
            for x in a.x..=z.x {
                for y in a.y..=z.y {
                    for w in a.z..=z.z {
                        near.entry((x, y, w)).or_default().push(i);
                    }
                }
            }
        }
        // Evenly over half a ball, more of them straight ahead, as a matte surface sees it.
        const N: usize = 18;
        let ways = (0..N)
            .map(|k| {
                let (r, a) = (((k as f32 + 0.5) / N as f32).sqrt(), k as f32 * 2.399_963);
                Vec3::new(r * a.cos(), r * a.sin(), (1.0 - r * r).max(0.0).sqrt())
            })
            .collect();
        Self { world: BoxWorld::new(&solid), lamps: h.lamps.clone(), near, ways }
    }

    /// Sky and lamplight on every corner of a batch.
    fn on(&self, b: &Batch, hands: usize) -> Vec<[f32; 2]> {
        // On something small it is the same all over: its middle stands for the corners.
        let mut spots: Vec<(Vec3, Vec3, f32)> = b.pos.iter().zip(&b.nor).map(|(p, n)| (Vec3::from(*p), Vec3::from(*n), 20.0)).collect();
        for q in b.idx.as_chunks::<6>().0 {
            let f = q[0];
            if *q != [f, f + 1, f + 2, f, f + 2, f + 3] {
                continue;
            }
            let r = f as usize..f as usize + 4;
            let mid = spots[r.clone()].iter().map(|s| s.0).sum::<Vec3>() * 0.25;
            if spots[r.clone()].iter().all(|s| s.0.distance(mid) < 0.42) {
                spots[r].iter_mut().for_each(|s| (s.0, s.2) = (mid, 6.0));
            }
        }
        let part = |spots: &[(Vec3, Vec3, f32)]| {
            let mut known: std::collections::HashMap<[i32; 6], [f32; 2]> = default();
            spots
                .iter()
                .map(|(p, n, fine)| {
                    // Corners that meet share what they see.
                    let key = [(p.x * fine) as i32, (p.y * fine) as i32, (p.z * fine) as i32, (n.x * 4.0) as i32, (n.y * 4.0) as i32, (n.z * 4.0) as i32];
                    *known.entry(key).or_insert_with(|| self.at(*p, *n))
                })
                .collect::<Vec<_>>()
        };
        let each = spots.len().div_ceil(hands).max(4000);
        std::thread::scope(|s| {
            let jobs: Vec<_> = spots.chunks(each).map(|c| s.spawn(move || part(c))).collect();
            jobs.into_iter().flat_map(|j| j.join().expect("light thread")).collect()
        })
    }

    fn at(&self, p: Vec3, n: Vec3) -> [f32; 2] {
        let from = p + n * 0.06;
        let u = if n.y.abs() > 0.7 { Vec3::X } else { Vec3::Y.cross(n).normalize_or(Vec3::X) };
        let v = n.cross(u);
        // The corners of a wall lie in the floor and in the next wall: a step out of those.
        let free = |q: &Vec3| !self.world.overlaps(Capsule { radius: 0.02, height: 0.04 }, *q - Vec3::Y * 0.02);
        const STEPS: [(f32, f32); 9] = [(0.0, 0.0), (1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)];
        let from = STEPS.iter().map(|(a, b)| from + (u * *a + v * *b) * 0.09).find(free).unwrap_or(from);
        let (mut sky, mut round) = (0.0, 0.0);
        for w in &self.ways {
            let d = u * w.x + v * w.y + n * w.z;
            match self.world.cast_ray(from, d, 45.0) {
                // The street is a canyon: mostly walls, and sky further up.
                None => sky += 0.30 + 0.70 * d.y.clamp(0.0, 1.0).sqrt() - 0.18 * (-d.y).max(0.0),
                Some(h) => round += (h.dist / 1.4).clamp(0.12, 1.0),
            }
        }
        let share = 1.0 / self.ways.len() as f32;
        let (sky, round) = (sky * share, round * share);
        let mut lamps = 0.0;
        let c = (from / PATCH).floor().as_ivec3();
        for i in self.near.get(&(c.x, c.y, c.z)).into_iter().flatten() {
            let (at, _, reach) = self.lamps[*i];
            let to = at - from;
            let far = to.length();
            // They shine down, and a little to the sides.
            let (on, out) = (to.dot(n) / far.max(0.1), to.y / far.max(0.1));
            if far > reach * 1.25 || out < -0.05 || on < -0.15 && n.y > -0.5 {
                continue;
            }
            let fade = (1.0 - (far / (reach * 1.25)).powi(4)).max(0.0);
            let wide = 0.25 + 0.75 * out.max(0.0);
            let k = (on.max(0.0) * wide * 12.0 / (far * far + 1.6)) * fade;
            if k > 0.004 && self.world.cast_ray(from, to / far, far - 0.12).is_none() {
                lamps += k;
            }
        }
        // Whatever is lit throws light back on everything it sees.
        [sky.clamp(0.0, 1.0), (lamps + 0.36 * round + 0.04).min(4.0)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rooms_have_light_and_their_windows_let_day_in() {
        let city = City::generate(shared::DEFAULT_SEED);
        let all = houses(&city);
        assert!(all.len() >= 25, "{} houses", all.len());
        let began = std::time::Instant::now();
        let (mut most, mut sum) = (0, 0);
        for h in all.iter().skip(3).step_by(6).take(6) {
            let one = std::time::Instant::now();
            let (plain, lit) = h.fine();
            println!("house {}: {} things, {} spots, {:.0} ms", h.index, h.shell.len() + h.inside.len(), lit.values().map(|l| l.1.len()).sum::<usize>(), one.elapsed().as_secs_f32() * 1000.0);
            let count: usize = plain.values().chain(lit.values().map(|l| &l.0)).map(|b| b.idx.len() / 3).sum();
            (most, sum) = (most.max(count), sum + count);
            // Of all there is to walk on, nothing is black, and nothing burns.
            let on_floor = |p: &[f32; 3]| h.floors.iter().any(|f| (f.0 - p[1]).abs() < 0.005);
            let looks = [Look::Marble, Look::Wood, Look::Carpet];
            let floors: Vec<[f32; 2]> = lit.iter().filter(|l| looks.contains(l.0)).flat_map(|(_, (b, s))| b.pos.iter().zip(&b.nor).zip(s).filter(|((p, n), _)| n[1] > 0.9 && on_floor(p)).map(|n| *n.1)).collect();
            let dark = floors.iter().filter(|s| s[1] < 0.10).count();
            assert!(dark * 10 < floors.len(), "{dark} of {} spots without a lamp in house {}", floors.len(), h.index);
            assert!(floors.iter().all(|s| s[1] < 3.6));
            let day = floors.iter().filter(|s| s[0] > 0.04).count();
            assert!(day * 12 > floors.len(), "{day} of {} spots see the sky in house {}", floors.len(), h.index);
            // From the street it closes: a pane for every opening.
            assert!(h.plain().contains_key(&h.key(Look::Vista)));
        }
        println!("{most} triangles at most, {sum} in six, in {:.0} ms", began.elapsed().as_secs_f32() * 1000.0);
        assert!(most < 260_000);
    }

    #[test]
    fn splitting_changes_no_area() {
        let mut b = Batch::default();
        b.quad([Vec3::ZERO, Vec3::X * 7.0, Vec3::new(7.0, 0.0, 5.0), Vec3::Z * 5.0], Vec3::Y, (Vec3::X, Vec3::Z), [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y], Vec3::ONE);
        b.tri([Vec3::ZERO, Vec3::X, Vec3::Y], Vec3::Z, Vec2::ZERO, Vec3::ONE);
        let area = |b: &Batch| b.idx.chunks(3).map(|t| { let [p, q, r] = [t[0], t[1], t[2]].map(|i| Vec3::from(b.pos[i as usize])); (q - p).cross(r - p).length() * 0.5 }).sum::<f32>();
        let before = area(&b);
        let after = b.split(1.9);
        assert!((area(&after) - before).abs() < 1e-3 && after.idx.len() == (4 * 3 * 6) + 3);
    }
}
