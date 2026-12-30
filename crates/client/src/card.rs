//! What is under way, on the screen: the clock with the last split, the list beside it,
//! the numbers before a race, the words of a lesson, and the verdict.

use crate::binds::{Action, Binds};
use crate::city_view::CityRes;
use crate::contest::{Contest, Now, STAYS};
use crate::hud::{HudRoot, text};
use crate::icons::{Icon, Icons, metal};
use crate::missions::Jobs;
use crate::player::Player;
use crate::races::{Racing, countdown};
use crate::room::Room;
use crate::school::School;
use crate::session::Session;
use crate::settings::Settings;
use crate::trials::Trials;
use crate::ui::{AMBER, CYAN, DIM, FAINT, GREEN, HAIR, ONE_LINE, ORANGE, PALE, RED, fill, groove, key_cap, micro, panel, rule};
use bevy::prelude::*;
use shared::missions::{Kind, Task};
use shared::protocol::{Phase, format_ms};


/// The parts that stay, and are only filled anew.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// Where the clock hangs: beside the gear, or below it where there is no room.
    Shelf,
    Top,
    Caption,
    Clock,
    Delta,
    Goal,
    Bar,
    BarFill,
    Side,
    Count,
    Lesson,
    Verdict,
}

/// Made again whenever what it says changes.
#[derive(Component)]
pub struct Built(Part);

fn abs() -> Node {
    Node { position_type: PositionType::Absolute, ..default() }
}

pub fn setup(mut commands: Commands, root: Query<Entity, With<HudRoot>>) {
    let Ok(root) = root.single() else { return };
    commands.entity(root).with_children(|p| {
        p.spawn((Part::Shelf, Node { width: percent(100), top: px(28), justify_content: JustifyContent::Center, ..abs() })).with_children(|p| {
            let (node, glass) = panel(34.0, 13.0, 0.0);
            p.spawn((Part::Top, Node { align_items: AlignItems::Center, min_width: px(330), ..node }, glass, Visibility::Hidden)).with_children(|p| {
                p.spawn((Part::Caption, Text::default(), micro(14.0, DIM)));
                p.spawn((Part::Clock, Text::default(), ONE_LINE, text(54.0, 700, PALE)));
                p.spawn((Part::Delta, Text::default(), ONE_LINE, text(23.0, 600, CYAN)));
                p.spawn((Part::Goal, Text::default(), ONE_LINE, text(18.0, 500, DIM)));
                p.spawn((Part::Bar, Node { width: percent(100), margin: UiRect::top(px(7)), ..default() }, Visibility::Hidden)).with_children(|p| {
                    p.spawn(groove(5.0)).with_child((Part::BarFill, fill(ORANGE)));
                });
            });
        });
        p.spawn((Part::Side, Node { right: px(26), top: px(150), width: px(268), ..abs() }));
        p.spawn(Node { width: percent(100), top: percent(26), justify_content: JustifyContent::Center, ..abs() }).with_child((Part::Count, Text::default(), ONE_LINE, text(190.0, 700, PALE)));
        // Beside the gear, which stays in view while one learns to use it.
        p.spawn((Part::Lesson, Node { left: px(26), top: px(62), ..abs() }));
        p.spawn((Part::Verdict, Node { width: percent(100), top: percent(19), justify_content: JustifyContent::Center, ..abs() }));
    });
}

/// Colour of being this much ahead or behind.
fn against(d: f32) -> Color {
    if d < 0.0 { GREEN } else { RED }
}

fn signed(d: f32) -> String {
    format!("{}{:.2}", if d < 0.0 { "-" } else { "+" }, d.abs())
}

/// One line of the list on the right.
#[derive(Clone, PartialEq, Debug)]
pub struct Line {
    left: String,
    right: String,
    extra: Option<(String, bool)>,
    bright: bool,
}

/// A lesson as it is written: its place, its title, its words in pieces, keys marked.
#[derive(Clone, PartialEq, Debug)]
pub struct Words {
    place: String,
    title: String,
    say: Vec<(String, bool)>,
    did: bool,
    asks: bool,
}

/// Everything there is to say just now.
#[derive(Default, PartialEq, Debug)]
pub struct Said {
    caption: String,
    clock: String,
    clock_color: Option<Color>,
    delta: Option<(String, Color)>,
    goal: String,
    bar: Option<f32>,
    side: (String, Vec<Line>),
    count: String,
    lesson: Option<Words>,
}

/// Break the words of a lesson where keys stand in them.
fn pieces(say: &str, binds: &Binds) -> Vec<(String, bool)> {
    let mut out = vec![];
    let mut rest = say;
    while let Some((a, b)) = rest.find('{').and_then(|a| Some((a, a + rest[a..].find('}')?))) {
        out.push((rest[..a].to_string(), false));
        let id = &rest[a + 1..b];
        out.push((Action::from_id(id).map_or(id.to_string(), |a| binds.short(a).to_string()), true));
        rest = &rest[b + 1..];
    }
    out.push((rest.to_string(), false));
    out.retain(|p| !p.0.is_empty());
    out
}

#[allow(clippy::too_many_arguments)]
fn say(contest: &Contest, trials: &Trials, jobs: &Jobs, racing: &Racing, school: &School, session: &Session, city: &CityRes, player: &Player, room: &Room, binds: &Binds) -> Said {
    let mut s = Said::default();
    let clock = |t: f32| format_ms((t.max(0.0) * 1000.0) as u32);
    let list = |splits: &[(f32, Option<f32>)], of: usize| {
        let from = splits.len().saturating_sub(7);
        splits.iter().enumerate().skip(from).map(|(i, (t, d))| Line { left: if i + 1 == of { "Finish".into() } else { format!("Ring {}", i + 1) }, right: clock(*t), extra: d.map(|d| (signed(d), d < 0.0)), bright: i + 1 == splits.len() }).collect::<Vec<_>>()
    };
    if let (Some(c), Some(t)) = (trials.active, trials.time()) {
        let course = &city.city.courses[c];
        s.caption = format!("{}   {}", course.name, if trials.geared { "GEARED" } else { "GEARLESS" });
        s.clock = clock(t);
        s.delta = trials.delta.filter(|d| d.1 < 3.0).map(|d| (signed(d.0), against(d.0)));
        let best = trials.best[c][trials.geared as usize].ms;
        s.goal = format!("ring {}/{}{}", trials.next_gate(), course.gates.len() - 1, if best > 0 { format!("   best {}", format_ms(best)) } else { String::new() });
        s.side = ("SPLITS".into(), list(&trials.splits, course.gates.len() - 1));
        return s;
    }
    match contest.now {
        Now::Trial(c, geared) if contest.verdict.is_none() => {
            let course = &city.city.courses[c];
            s.caption = format!("{}   {}", course.name, if geared { "GEARED" } else { "GEARLESS" });
            s.goal = "The clock starts as you leave the ring".into();
        }
        Now::Mission(m) if jobs.at.is_some() => {
            let m = &city.city.missions[m];
            s.caption = m.name.into();
            let left = jobs.left();
            s.clock = clock(left);
            s.clock_color = (left < 10.0).then_some(RED);
            let n = m.tasks.len();
            if let Some(t) = m.tasks.get(jobs.go.task) {
                s.goal = if n > 1 { format!("{}/{n}   {}", jobs.go.task + 1, t.text()) } else { t.text() };
                if let Task::Reach(at, _) = t {
                    s.goal += &format!("   {:.0} m", at.distance(player.sim.pos));
                } else {
                    s.bar = Some(jobs.go.share.clamp(0.0, 1.0));
                }
            }
        }
        Now::Race(k) => {
            let course = &city.city.races[k];
            s.caption = course.name.into();
            let state = racing.state(session).cloned().unwrap_or_default();
            let rows = racing.standings(&city.city, session, player);
            let line = |(i, r): (usize, &crate::races::Row)| Line { left: format!("{}   {}", i + 1, r.name), right: r.detail.clone(), extra: None, bright: r.me };
            s.side = (if state.phase == Phase::Open { "ON THE GRID" } else { "STANDINGS" }.into(), rows.iter().enumerate().map(line).collect());
            match state.phase {
                Phase::Open => {
                    let key = binds.short(Action::RaceBoard);
                    let ready = rows.iter().find(|r| r.me).is_some_and(|r| r.detail == "ready");
                    s.goal = if ready { "Waiting for the others".into() } else { format!("[{key}] when you are ready") };
                    s.clock = if state.geared { "GEARED" } else { "GEARLESS" }.into();
                }
                Phase::Set { .. } => {
                    if let Some(t) = countdown(&state, room.clock) {
                        s.count = if t <= 3.0 { format!("{}", t.ceil() as i32) } else { "READY".into() };
                    }
                    s.goal = "Hold on".into();
                }
                _ => {}
            }
            if let Some(t) = racing.clock().filter(|_| state.phase != Phase::Open) {
                s.clock = clock(t);
                s.goal = if racing.finished() { "Through".into() } else { format!("ring {}/{}", racing.next_gate(), course.gates.len() - 1) };
                s.delta = racing.delta.filter(|d| d.1 < 3.0).map(|d| (format!("{} to gold", signed(d.0)), against(d.0)));
                if t < 0.9 {
                    s.count = "GO".into();
                }
            }
        }
        Now::Lesson(st, l) => {
            if let Some(lesson) = school.lesson(&city.city) {
                let stage = &city.city.stages[st];
                s.lesson = Some(Words {
                    place: format!("{}   {} of {}", stage.name.to_uppercase(), l + 1, stage.lessons.len()),
                    title: lesson.title.into(),
                    say: pieces(lesson.say, binds),
                    did: school.pupil.did,
                    asks: !lesson.tricks.is_empty() || lesson.roll,
                });
            }
        }
        _ => {}
    }
    s
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update(
    mut commands: Commands,
    (contest, trials, jobs, racing, school): (Res<Contest>, Res<Trials>, Res<Jobs>, Res<Racing>, Res<School>),
    (session, city, player, room, settings, icons): (Res<Session>, Res<CityRes>, Res<Player>, Res<Room>, Res<Settings>, Res<Icons>),
    mut parts: Query<(Entity, &Part, Option<&mut Text>, Option<&mut TextColor>, Option<&mut Visibility>, &mut Node), Without<Built>>,
    built: Query<(Entity, &Built)>,
    (windows, ui): (Query<&Window>, Res<UiScale>),
    mut was: Local<Said>,
    mut verdict: Local<Option<(String, String)>>,
) {
    let now = say(&contest, &trials, &jobs, &racing, &school, &session, &city, &player, &room, &settings.binds);
    let set = |t: Option<Mut<Text>>, s: &str| {
        if let Some(mut t) = t
            && t.0 != s
        {
            t.0 = s.into();
        }
    };
    let shown = |v: Option<Mut<Visibility>>, on: bool| {
        if let Some(mut v) = v {
            v.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden });
        }
    };
    // A verdict has the screen to itself.
    let over = contest.verdict.as_ref();
    let clear = |commands: &mut Commands, p: Part| {
        for (e, b) in &built {
            if b.0 == p {
                commands.entity(e).try_despawn();
            }
        }
    };
    let said = over.map(|v| (v.title.clone(), v.big.clone()));
    for (e, part, text_, color, vis, mut node) in &mut parts {
        match part {
            Part::Shelf => {
                // Half the clock, and the gear at its widest.
                let wide = windows.single().map_or(1920.0, |w| w.width()) / ui.0;
                let top = px(if wide * 0.5 > 175.0 + 48.0 + 716.0 { 28 } else { 146 });
                if node.top != top {
                    node.top = top;
                }
            }
            Part::Top => shown(vis, !now.caption.is_empty() && over.is_none()),
            Part::Caption => set(text_, &now.caption),
            Part::Clock => {
                set(text_, &now.clock);
                if let Some(mut c) = color {
                    c.set_if_neq(TextColor(now.clock_color.unwrap_or(PALE)));
                }
                let show = if now.clock.is_empty() { Display::None } else { Display::Flex };
                if node.display != show {
                    node.display = show;
                }
            }
            Part::Delta => {
                set(text_, now.delta.as_ref().map_or("", |d| &d.0));
                if let (Some(mut c), Some(d)) = (color, &now.delta) {
                    c.set_if_neq(TextColor(d.1));
                }
            }
            Part::Goal => set(text_, &now.goal),
            Part::Bar => {
                shown(vis, now.bar.is_some());
                let show = if now.bar.is_some() { Display::Flex } else { Display::None };
                if node.display != show {
                    node.display = show;
                }
            }
            Part::BarFill => {
                let w = percent(now.bar.unwrap_or(0.0) * 100.0);
                if node.width != w {
                    node.width = w;
                }
            }
            Part::Count => {
                set(text_, &now.count);
                if let Some(mut c) = color {
                    c.set_if_neq(TextColor(if now.count == "GO" { GREEN } else if now.count == "READY" { DIM } else { ORANGE }));
                }
            }
            Part::Side if now.side != was.side => {
                clear(&mut commands, Part::Side);
                if !now.side.1.is_empty() {
                    commands.entity(e).with_children(|p| side(p, &now.side.0, &now.side.1));
                }
            }
            Part::Lesson if now.lesson != was.lesson => {
                clear(&mut commands, Part::Lesson);
                if let Some(l) = &now.lesson {
                    commands.entity(e).with_children(|p| lesson(p, l, &icons, &settings.binds));
                }
            }
            Part::Verdict if said != *verdict => {
                clear(&mut commands, Part::Verdict);
                if let Some(v) = over {
                    let kind = match contest.now {
                        Now::Mission(_) => (Action::MissionBoard, "Missions"),
                        Now::Race(_) => (Action::RaceBoard, "Ready for another"),
                        Now::Free | Now::Trial(..) => (Action::TrialBoard, "Time trials"),
                        Now::Lesson(..) => (Action::MissionBoard, "Missions"),
                    };
                    commands.entity(e).with_children(|p| result(p, v, kind, &icons, &settings.binds));
                }
            }
            _ => {}
        }
    }
    *was = now;
    *verdict = said;
}

fn side(p: &mut ChildSpawnerCommands, title: &str, lines: &[Line]) {
    let (node, glass) = panel(18.0, 14.0, 4.0);
    p.spawn((Built(Part::Side), Node { width: percent(100), ..node }, glass)).with_children(|p| {
        p.spawn((Text::new(title), micro(12.5, FAINT))).try_insert(Node { margin: UiRect::bottom(px(4)), ..default() });
        for l in lines {
            p.spawn(Node { width: percent(100), justify_content: JustifyContent::SpaceBetween, column_gap: px(8), ..default() }).with_children(|p| {
                p.spawn((Text::new(&l.left), ONE_LINE, text(17.0, if l.bright { 700 } else { 500 }, if l.bright { PALE } else { DIM })));
                p.spawn(Node { column_gap: px(10), ..default() }).with_children(|p| {
                    if let Some((d, good)) = &l.extra {
                        p.spawn((Text::new(d), ONE_LINE, text(17.0, 600, if *good { GREEN } else { RED })));
                    }
                    p.spawn((Text::new(&l.right), ONE_LINE, text(17.0, 600, if l.bright { PALE } else { DIM })));
                });
            });
        }
    });
}

fn lesson(p: &mut ChildSpawnerCommands, l: &Words, icons: &Icons, binds: &Binds) {
    let (node, glass) = panel(28.0, 20.0, 9.0);
    p.spawn((Built(Part::Lesson), Node { width: px(790), ..node }, glass)).with_children(|p| {
        p.spawn(Node { column_gap: px(14), align_items: AlignItems::Center, ..default() }).with_children(|p| {
            p.spawn(icons.at(Icon::Cap, 34.0, ORANGE));
            p.spawn(Node { flex_direction: FlexDirection::Column, ..default() }).with_children(|p| {
                p.spawn((Text::new(&l.place), micro(13.0, FAINT)));
                p.spawn((Text::new(&l.title), ONE_LINE, text(30.0, 700, PALE)));
            });
        });
        p.spawn((Text::default(), text(20.0, 400, DIM))).with_children(|p| {
            for (s, key) in &l.say {
                let shown = if *key { format!("[{s}]") } else { s.clone() };
                p.spawn((TextSpan::new(shown), text(20.0, if *key { 700 } else { 400 }, if *key { CYAN } else { DIM })));
            }
        });
        p.spawn(Node { width: percent(100), justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Center, margin: UiRect::top(px(2)), ..default() }).with_children(|p| {
            p.spawn(Node { column_gap: px(8), align_items: AlignItems::Center, ..default() }).with_children(|p| {
                if l.did {
                    p.spawn(icons.at(Icon::Tick, 18.0, GREEN));
                }
                let s = if l.did { "That is it. Now through the ring" } else if l.asks { "Do it, and go through the ring" } else { "Go through the ring" };
                p.spawn((Text::new(s), ONE_LINE, text(17.0, 600, if l.did { GREEN } else { AMBER })));
            });
            p.spawn(Node { column_gap: px(9), align_items: AlignItems::Center, ..default() }).with_children(|p| {
                key_cap(p, binds.short(Action::RestartTrial), 13.0, DIM);
                p.spawn((Text::new("Again from the start"), ONE_LINE, text(15.5, 500, FAINT)));
            });
        });
    });
}

fn result(p: &mut ChildSpawnerCommands, v: &crate::contest::Verdict, (board, to): (Action, &str), icons: &Icons, binds: &Binds) {
    let (node, glass) = panel(48.0, 28.0, 4.0);
    let glow = v.medal.map_or(HAIR, metal);
    p.spawn((Built(Part::Verdict), Node { align_items: AlignItems::Center, min_width: px(500), ..node }, glass, Outline { width: px(1.5), offset: px(0), color: glow.with_alpha(0.55) }, BoxShadow::new(glow.with_alpha(if v.medal.is_some() { 0.20 } else { 0.0 }), px(0), px(0), px(4), px(46)))).with_children(|p| {
        if let Some(m) = v.medal {
            p.spawn(icons.at(Icon::Medal, 92.0, metal(m)));
            p.spawn((Text::new(m.name().to_uppercase()), micro(18.0, metal(m))));
        }
        p.spawn((Text::new(&v.title), ONE_LINE, text(19.0, 600, DIM), Node { margin: UiRect::top(px(6)), ..default() }));
        p.spawn((Text::new(&v.big), ONE_LINE, text(60.0, 700, if v.good { PALE } else { RED })));
        p.spawn((Text::new(&v.small), ONE_LINE, text(20.0, 500, DIM)));
        if v.xp > 0 {
            p.spawn((Text::new(format!("+{} XP", v.xp)), ONE_LINE, text(21.0, 700, CYAN), Node { margin: UiRect::top(px(4)), ..default() }));
        }
        p.spawn((rule(false), Pickable::IGNORE)).try_insert(Node { width: percent(100), height: px(1), margin: UiRect::new(px(0), px(0), px(14), px(10)), ..default() });
        p.spawn(Node { column_gap: px(30), ..default() }).with_children(|p| {
            for (a, s) in [(Action::RestartTrial, "Again"), (board, to)] {
                p.spawn(Node { column_gap: px(10), align_items: AlignItems::Center, ..default() }).with_children(|p| {
                    key_cap(p, binds.short(a), 15.0, PALE);
                    p.spawn((Text::new(s), ONE_LINE, text(17.5, 600, DIM)));
                });
            }
        });
    });
    let _ = STAYS;
}

/// The icon that goes with a kind of mission.
pub fn kind_icon(k: Kind) -> Icon {
    match k {
        Kind::Courier => Icon::Parcel,
        Kind::Ascent => Icon::Peak,
        Kind::Flow => Icon::Flame,
        Kind::Purist => Icon::Hand,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::binds::Bind;

    #[test]
    fn lessons_name_the_keys_somebody_really_has() {
        let mut b = Binds::default();
        b.set(Action::UpMovement, 0, Bind::Key(KeyCode::KeyK));
        assert_eq!(pieces("Press {UpMovement} now.", &b), [("Press ".into(), false), ("K".into(), true), (" now.".into(), false)]);
        // Every name in every lesson is one of an action, or somebody would read a riddle.
        let city = shared::city::City::generate(shared::DEFAULT_SEED);
        for l in city.stages.iter().flat_map(|s| &s.lessons) {
            for part in l.say.split('{').skip(1) {
                let id = part.split('}').next().unwrap();
                assert!(Action::from_id(id).is_some(), "{}: nobody knows {id}", l.title);
            }
        }
    }
}
