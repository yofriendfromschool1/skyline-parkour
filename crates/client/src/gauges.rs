//! The bars in the middle of the screen: whatever runs out, comes back or counts down.
//!
//! All of one kind, and one rule for all of them: a bar is there while it has something to
//! say. Once it is full again, or over, it fades and the others close up. With nothing
//! going on there is nothing on the screen.

use crate::binds::Action;
use crate::hud::{Feed, text};
use crate::player::Player;
use crate::settings::Settings;
use crate::glass::{self, Glass};
use crate::ui::{AMBER, CYAN, DIM, GREEN, ONE_LINE, PALE, RED, fill, groove, micro, panel};
use bevy::prelude::*;
use shared::loadout::{BackGear, LegGear};
use shared::movement::{Denied, MoveState};

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gauge {
    /// How long until a fall kills.
    Fall,
    Health,
    /// Glider or wingsuit.
    Flight,
    Stim,
    Slide,
    /// Arms left to hang on a wall by.
    Drop,
    Charge,
    /// Pulse Thrusters Momentum Capacitor bar (captures H+V peak speed, uncapped with Uncapper).
    Thrust,
}

impl Gauge {
    pub const ALL: [Self; 8] = [Self::Fall, Self::Health, Self::Flight, Self::Stim, Self::Slide, Self::Drop, Self::Charge, Self::Thrust];
}

/// How much of a gauge can be seen, and for how long it has had nothing to say.
#[derive(Component, Default)]
pub struct Fade {
    pub alpha: f32,
    calm: f32,
}

#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Name,
    Value,
    Track,
    Bar,
}

const WIDE: f32 = 340.0;
/// It stays this long after the last thing it had to say, then goes this fast.
const LINGER: f32 = 0.35;
const GONE: f32 = 0.30;

pub fn spawn(p: &mut ChildSpawnerCommands) {
    p.spawn((Node { position_type: PositionType::Absolute, width: percent(100), bottom: px(40), flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: px(8), ..default() }, Pickable::IGNORE)).with_children(|p| {
        for (n, g) in Gauge::ALL.into_iter().enumerate() {
            let (node, _) = panel(18.0, 10.0, 8.0);
            p.spawn((g, Fade::default(), Node { width: px(WIDE), display: Display::None, ..node }, MaterialNode(glass::FADES[n].clone()), Pickable::IGNORE)).with_children(|p| {
                p.spawn(Node { justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Baseline, ..default() }).with_children(|p| {
                    p.spawn((g, Part::Name, Text::default(), micro(13.0, DIM)));
                    p.spawn((g, Part::Value, Text::default(), ONE_LINE, text(18.0, 600, PALE)));
                });
                p.spawn((g, Part::Track, groove(6.0), Outline { width: px(1.5), offset: px(2.0), color: Color::NONE })).with_child((g, Part::Bar, fill(PALE)));
            });
        }
    });
}

/// What a gauge says just now.
struct Reading {
    share: f32,
    name: String,
    value: String,
    bar: Color,
    word: Color,
    ring: Color,
}

/// Nothing, when there is nothing to say.
fn read(g: Gauge, player: &Player, settings: &Settings, feed: &Feed, clock: f32) -> Option<Reading> {
    let (p, tune) = (&player.sim, &player.tune);
    let key = |a: Action| settings.binds.short(a);
    let plain = |share: f32, name: &str, value: String, c: Color| Reading { share, name: name.into(), value, bar: c, word: c, ring: Color::NONE };
    // Blinks when it is about to be over.
    let blink = if (clock * 5.0).fract() < 0.4 { 0.35 } else { 1.0 };
    match g {
        Gauge::Fall => {
            let left = p.fall_bar(tune)?;
            let c = AMBER.mix(&Color::srgb(0.95, 0.08, 0.14), 1.0 - left);
            let mut r = plain(left, "FALLING", if left > 0.0 { "ROLL".into() } else { "ROLL OR DIE".into() }, c);
            r.ring = if left < 0.25 { c.with_alpha(blink) } else { Color::NONE };
            Some(r)
        }
        Gauge::Health => (p.health < 99.5 && p.state != MoveState::Dead).then(|| {
            // Ducked down it mends fast: a calm green that breathes. Otherwise the bar says
            // which key does that.
            let mending = p.mending(tune) == Some(true);
            let c = RED.mix(&AMBER, (p.health / 100.0 - 0.3).clamp(0.0, 1.0));
            let breath = 0.5 + 0.5 * (clock * 5.0).sin();
            let c = if mending { c.mix(&GREEN, 0.75 + 0.25 * breath) } else { c };
            let name = if mending { "RECOVERING".into() } else { format!("HEALTH  [{}]", key(Action::Crouch)) };
            let mut r = plain(p.health / 100.0, &name, format!("{:.0}", p.health.max(1.0)), c);
            r.ring = if mending { GREEN.with_alpha(0.25 + 0.35 * breath) } else { Color::NONE };
            r
        }),
        Gauge::Flight => {
            if player.sim.is_reborn() && player.sim.reborn_loadout.cable != shared::loadout::RebornCable::CableGlider {
                return None;
            }
            let (k, secs) = p.flight_left(tune)?;
            let flash = feed.refill.map_or(0.0, |age| (1.0 - age / 0.7).clamp(0.0, 1.0));
            if k > 0.995 && !p.flying() && flash <= 0.0 {
                return None;
            }
            let low = k < 0.18 && p.flying();
            let c = if k < 0.18 { RED } else if k < 0.40 { AMBER } else { CYAN }.mix(&Color::WHITE, flash);
            let name = if player.sim.is_reborn() { "AERO-WING" } else if player.loadout.back == BackGear::Glider { "GLIDE" } else { "WINGSUIT" };
            Some(Reading {
                share: k,
                name: format!("{name}  [{}]", key(Action::UseBackGear)),
                value: if flash > 0.0 { "REFILLED".into() } else { format!("{secs:.1} s") },
                bar: c.with_alpha(if low { blink } else { 1.0 }),
                word: if flash > 0.0 { GREEN.mix(&Color::WHITE, flash) } else if k < 0.40 { c } else { PALE },
                ring: if flash > 0.0 { GREEN.with_alpha(flash) } else if low { RED.with_alpha(0.9 * blink) } else { Color::NONE },
            })
        }
        Gauge::Stim => {
            if p.is_reborn() || player.loadout.back != BackGear::Overdrive {
                return None;
            }
            let name = format!("STIM  [{}]", key(Action::UseBackGear));
            if let Some(used) = p.stim_used(tune) {
                let ripe = used >= tune.overdrive_perfect;
                let c = if ripe { RED } else { GREEN.mix(&AMBER, used) };
                let mut r = plain(1.0 - used, &name, if ripe { "NOW".into() } else { format!("{:.0} s", p.overdrive.ceil()) }, c);
                r.ring = if ripe { RED.with_alpha(blink) } else { Color::NONE };
                return Some(r);
            }
            let back = p.back_charge(tune);
            (back < 0.999).then(|| plain(back, &name, format!("{:.0}%", back * 100.0), AMBER))
        }
        Gauge::Slide => {
            let left = p.slide_left();
            let on = p.state == MoveState::Slide;
            let refused = matches!(feed.denied, Some((Denied::Slide, age)) if age < 0.3);
            (on || left < 0.995).then(|| {
                let c = if left < 0.25 { RED } else if on { CYAN } else { AMBER };
                let mut r = plain(left, "SLIDE", format!("{:.1} s", left * p.slide_length(tune)), c);
                r.ring = if refused { RED } else { Color::NONE };
                r
            })
        }
        Gauge::Drop => {
            if p.is_reborn() {
                return None;
            }
            let left = p.drop_left();
            let on = p.state == MoveState::Dropdown;
            (on || left < 0.995).then(|| {
                let c = if left < 0.25 { RED } else if on { CYAN } else { AMBER };
                let mut r = plain(left, &format!("DROPDOWN  [{}]", key(Action::DownMovement)), format!("{:.1} s", left * p.drop_length(tune)), c);
                r.ring = if on && left < 0.25 { RED.with_alpha(blink) } else { Color::NONE };
                r
            })
        }
        Gauge::Charge => {
            if p.is_reborn() {
                return None;
            }
            let (left, back) = p.charge_bar(tune);
            let on = left > 0.0;
            let early = matches!(feed.denied, Some((Denied::Charge, age)) if age < 0.25);
            (on || back < 0.999).then(|| {
                let mut r = plain(if on { left } else { back }, &format!("CHARGE  [{}]", key(Action::Charge)), if on { "CHARGED".into() } else { format!("{:.1} s", tune.charge_cooldown * (1.0 - back)) }, if on { GREEN } else { AMBER });
                r.ring = if on { GREEN } else if early { RED } else { Color::NONE };
                r
            })
        }
        Gauge::Thrust => {
            if p.is_reborn() || player.loadout.leg != LegGear::Thrusters {
                return None;
            }
            let (stored, fill, overdrive) = p.thrust_capacitor(tune);
            (stored > 11.5 || !p.grounded).then(|| {
                let ready = p.jet_ready();
                let c = if overdrive {
                    Color::srgb(1.0, 0.78, 0.18)
                } else if ready {
                    CYAN
                } else {
                    DIM
                };
                let label = if overdrive {
                    "THRUST CAP · UNCAPPED"
                } else if ready {
                    "THRUST CAPACITOR"
                } else {
                    "THRUST SPENT"
                };
                let mut r = plain(fill, label, format!("{stored:.0} m/s"), c);
                r.ring = if overdrive { c.with_alpha(0.75 + 0.25 * blink) } else { Color::NONE };
                r
            })
        }
    }
}

pub fn update(
    player: Res<Player>,
    settings: Res<Settings>,
    feed: Res<Feed>,
    time: Res<Time>,
    mut glass: Option<ResMut<Assets<Glass>>>,
    mut frames: Query<(&Gauge, &mut Fade, &mut Node), Without<Part>>,
    mut parts: Query<(&Gauge, &Part, Option<&mut Text>, Option<&mut TextColor>, &mut Node, Option<&mut BackgroundColor>, Option<&mut Outline>), Without<Fade>>,
) {
    let dt = time.delta_secs();
    let now = Gauge::ALL.map(|g| read(g, &player, &settings, &feed, time.elapsed_secs()));
    let at = |g: Gauge| Gauge::ALL.iter().position(|o| *o == g).unwrap_or(0);
    let mut alpha = [0.0; Gauge::ALL.len()];
    for (g, mut f, mut node) in &mut frames {
        let said = now[at(*g)].is_some();
        f.calm = if said { 0.0 } else { f.calm + dt };
        let next = if said { f.alpha + dt * 9.0 } else if f.calm > LINGER { f.alpha - dt / GONE } else { f.alpha }.clamp(0.0, 1.0);
        if f.alpha != next {
            f.alpha = next;
            if let Some(glass) = &mut glass {
                glass::fade(glass, at(*g), next);
            }
        }
        alpha[at(*g)] = next;
        let shown = if next > 0.0 { Display::Flex } else { Display::None };
        if node.display != shown {
            node.display = shown;
        }
    }
    for (g, part, words, color, mut node, back, ring) in &mut parts {
        let (a, r) = (alpha[at(*g)], &now[at(*g)]);
        let dim = |c: Color| c.with_alpha(c.alpha() * a);
        match part {
            Part::Name | Part::Value => {
                let (Some(mut words), Some(mut color)) = (words, color) else { continue };
                match r {
                    Some(r) => {
                        let (s, c) = if *part == Part::Name { (&r.name, DIM) } else { (&r.value, r.word) };
                        if words.0 != *s {
                            words.0.clone_from(s);
                        }
                        color.set_if_neq(TextColor(dim(c)));
                    }
                    // What it said last, going out with it.
                    None if a > 0.0 => {
                        let c = color.0.with_alpha(if *part == Part::Name { DIM.alpha() } else { 1.0 } * a);
                        color.set_if_neq(TextColor(c));
                    }
                    None if !words.0.is_empty() => words.0.clear(),
                    None => {}
                }
            }
            Part::Track => {
                if let Some(mut b) = back {
                    b.set_if_neq(BackgroundColor(dim(crate::ui::WELL)));
                }
                let c = r.as_ref().map_or(Color::NONE, |r| dim(r.ring));
                if let Some(mut o) = ring
                    && o.color != c
                {
                    o.color = c;
                }
            }
            Part::Bar => {
                // Over means full, but for the fall, which is over when it is over.
                let want = r.as_ref().map_or(if *g == Gauge::Fall { 0.0 } else { 100.0 }, |r| r.share.clamp(0.0, 1.0) * 100.0);
                let was = if let Val::Percent(v) = node.width { v } else { 0.0 };
                // Bars glide to where they belong; one that has just come is there.
                let next = if a < 0.2 || (want - was).abs() < 0.4 { want } else { was + (want - was) * (1.0 - (-18.0 * dt).exp()) };
                if next != was {
                    node.width = percent(next);
                }
                if let Some(mut b) = back {
                    let c = r.as_ref().map_or(b.0.with_alpha(a), |r| dim(r.bar));
                    b.set_if_neq(BackgroundColor(c));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness::Game;
    use bevy::prelude::{KeyCode, MouseButton};
    use shared::CollisionWorld;
    use shared::loadout::{LeftGear, Loadout};

    /// Every gauge on the screen, with how much of it can be seen.
    fn shown(g: &mut Game) -> Vec<(Gauge, f32)> {
        g.app.world_mut().query::<(&Gauge, &Fade, &Node)>().iter(g.app.world()).filter(|q| q.2.display != Display::None).map(|q| (*q.0, q.1.alpha)).collect()
    }

    #[test]
    fn with_nothing_going_on_there_is_no_bar_on_the_screen() {
        let mut g = Game::playing();
        for back in [BackGear::Glider, BackGear::Wingsuit, BackGear::Overdrive, BackGear::None] {
            let mut p = g.app.world_mut().resource_mut::<Player>();
            p.sim.loadout = Loadout { back, left: LeftGear::Grappler, ..Default::default() };
            p.loadout = p.sim.loadout;
            g.frames(90);
            assert_eq!(shown(&mut g), [], "{back:?} just worn");
        }
    }

    #[test]
    fn charge_shows_while_it_counts_and_is_gone_once_it_is_back() {
        let mut g = Game::playing();
        g.frames(60);
        g.tap_mouse(MouseButton::Middle);
        g.frames(10);
        assert!(shown(&mut g).iter().any(|s| s.0 == Gauge::Charge && s.1 > 0.9), "{:?}", shown(&mut g));
        assert!(g.sees("CHARGED"));
        // Half a second primed, then its wait.
        g.frames(60);
        assert!(g.sees("CHARGE") && !g.sees("CHARGED") && !g.sees("READY"));
        // Back at one: a moment later it has faded, and nothing is left of it.
        g.frames(100);
        assert_eq!(shown(&mut g), []);
        assert!(!g.sees("CHARGE"));
    }

    #[test]
    fn slides_blows_and_falls_show_theirs_only_as_long() {
        let mut g = Game::playing();
        g.frames(60);
        g.app.world_mut().resource_mut::<Player>().sim.strike(40.0);
        g.frames(12);
        assert!(g.sees("HEALTH") && shown(&mut g) == [(Gauge::Health, 1.0)]);
        // Three seconds of nothing, four and a half of healing.
        g.frames(60 * 9);
        assert_eq!(shown(&mut g), []);
        // Run, slide, stand.
        g.press(KeyCode::KeyW);
        g.frames(50);
        g.press(KeyCode::ShiftLeft);
        g.frames(12);
        assert!(shown(&mut g).iter().any(|s| s.0 == Gauge::Slide), "{:?}", g.player().sim.state);
        g.release(KeyCode::ShiftLeft);
        g.release(KeyCode::KeyW);
        g.frames(60 * 4);
        assert_eq!(shown(&mut g), []);
        // Over an edge with Down held on: the arms tire, and rest again.
        let mut p = g.app.world_mut().resource_mut::<Player>();
        p.sim.pos.y += 60.0;
        p.sim.grounded = false;
        g.frames(2);
        assert!(!shown(&mut g).iter().any(|s| s.0 == Gauge::Drop), "a fall is no dropdown");
        // A long way down.
        let mut p = g.app.world_mut().resource_mut::<Player>();
        p.sim.pos.y += 400.0;
        p.sim.vel.y = -30.0;
        p.sim.grounded = false;
        g.frames(8);
        assert!(g.sees("FALLING") && g.sees("ROLL"));
    }

    /// Stand by the edge of a roof near the start, which is all there is of the city in a
    /// test, and look out over it.
    fn at_an_edge(g: &mut Game) {
        let home = g.player().sim.pos;
        let city = &g.app.world().resource::<crate::city_view::CityRes>().city;
        let w = shared::BoxWorld::new(&city.solids);
        let b = city.buildings.iter().filter(|b| b.tower.is_none() && b.roof > 18.0 && b.center().distance(Vec2::new(home.x, home.z)) < 38.0).find(|b| {
            let at = Vec3::new(b.max.x - 0.8, b.roof, b.center().y);
            let over = at + Vec3::X * 1.4;
            !w.overlaps(shared::movement::STAND, at + Vec3::Y * 0.1) && w.cast_capsule(shared::movement::STAND, over + Vec3::Y * 0.5, Vec3::NEG_Y, 14.0).is_none()
        });
        let b = b.expect("some roof ends over a street");
        let at = Vec3::new(b.max.x - 0.8, b.roof + 0.05, b.center().y);
        g.app.world_mut().resource_mut::<Player>().teleport(at, -std::f32::consts::FRAC_PI_2);
        g.frames(20);
    }

    #[test]
    fn hanging_on_shows_its_bar_and_the_bar_goes_when_the_arms_are_rested() {
        let mut g = Game::playing();
        g.frames(30);
        at_an_edge(&mut g);
        g.press(KeyCode::ShiftLeft);
        g.frames(45);
        assert_eq!(g.player().sim.state, MoveState::Dropdown);
        assert!(shown(&mut g).iter().any(|s| s.0 == Gauge::Drop && s.1 > 0.9), "{:?}", shown(&mut g));
        assert!(g.sees("DROPDOWN"));
        let left = g.player().sim.drop_left();
        g.frames(30);
        assert!(g.player().sim.drop_left() < left - 0.15);
        g.release(KeyCode::ShiftLeft);
        // Off the wall it fills again, and then there is no bar any more.
        g.app.world_mut().resource_mut::<Player>().sim.respawn();
        g.frames(60 * 4);
        assert!(!shown(&mut g).iter().any(|s| s.0 == Gauge::Drop) && !g.sees("DROPDOWN"));
    }

    #[test]
    fn ducking_down_says_that_it_heals() {
        let mut g = Game::playing();
        g.frames(60);
        g.app.world_mut().resource_mut::<Player>().sim.strike(70.0);
        g.frames(12);
        assert!(g.sees("HEALTH") && !g.sees("RECOVERING"));
        g.press(KeyCode::ControlLeft);
        g.frames(60);
        assert!(g.sees("RECOVERING"), "{:?} {}", g.player().sim.state, g.player().sim.health);
        // Well again within four seconds, bar and all.
        g.frames(60 * 4);
        assert_eq!(shown(&mut g), []);
    }
}
