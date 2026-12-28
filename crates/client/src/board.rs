//! The board: every time trial, mission, race and lesson of the city, what it takes, what
//! has been won, and a way straight to the start.

use crate::args::Args;
use crate::audio::{Sfx, Sounds, play};
use crate::binds::Action;
use crate::card::kind_icon;
use crate::city_view::CityRes;
use crate::contest::{Contest, Now, Stage};
use crate::hud::text;
use crate::icons::{Icon, Icons, metal};
use crate::menu::{Menu, Page, save};
use crate::profile::Profile;
use crate::races::Racing;
use crate::session::Session;
use crate::settings::{Pacer, Settings};
use crate::trials::Trials;
use crate::ui::{AMBER, CYAN, DIM, FAINT, GLASS, GREEN, HAIR, HOT, ORANGE, PAGE, PALE, RED, rule};
use bevy::input::keyboard::KeyboardInput;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::text::LineBreak;
use shared::city::{City, Kit, Level};
use shared::loadout::SKINS;
use shared::pace::{Medal, limit};
use shared::progress::{lesson_key, mission_key, race_key, trial_key};
use shared::protocol::{Phase, format_ms};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Trials,
    Missions,
    Races,
    Lessons,
}

impl Tab {
    pub const ALL: [Tab; 4] = [Tab::Trials, Tab::Missions, Tab::Races, Tab::Lessons];

    fn title(self) -> &'static str {
        match self {
            Self::Trials => "TIME TRIALS",
            Self::Missions => "MISSIONS",
            Self::Races => "RACES",
            Self::Lessons => "TUTORIALS",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Trials => "Time trials",
            Self::Missions => "Missions",
            Self::Races => "Races",
            Self::Lessons => "Tutorials",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Trials => Icon::Watch,
            Self::Missions => Icon::Parcel,
            Self::Races => Icon::Flag,
            Self::Lessons => Icon::Cap,
        }
    }

    fn key(self) -> Option<Action> {
        match self {
            Self::Trials => Some(Action::TrialBoard),
            Self::Missions => Some(Action::MissionBoard),
            Self::Races => Some(Action::RaceBoard),
            Self::Lessons => None,
        }
    }
}

#[derive(Resource, Default)]
pub struct Board {
    pub tab: Tab,
    /// What is chosen on each page.
    chosen: [usize; 4],
    /// Open here once the game has begun.
    pub wanted: Option<Tab>,
    /// Which division's medals and times are shown.
    pub geared: bool,
    built: String,
}

impl Board {
    pub fn turn_to(&mut self, t: Tab) {
        self.tab = t;
    }

    pub fn at(&self) -> usize {
        self.chosen[self.tab as usize]
    }

    fn choose(&mut self, i: usize) {
        self.chosen[self.tab as usize] = i;
    }

    /// Open at a page, with whatever starts right here already chosen.
    pub fn open_at(&mut self, t: Tab, city: &City, here: Vec3) {
        self.tab = t;
        let near = |v: Vec<Vec3>| v.iter().position(|p| p.distance(here) < 6.0);
        let found = match t {
            Tab::Trials => near(city.courses.iter().map(|c| c.gates[0]).collect()),
            Tab::Missions => near(city.missions.iter().map(|m| m.start).collect()),
            Tab::Races => near(city.races.iter().map(|c| c.gates[0]).collect()),
            Tab::Lessons => None,
        };
        if let Some(i) = found {
            self.choose(i);
        }
    }
}

/// Lessons one after another, stage by stage.
fn lesson_at(city: &City, mut i: usize) -> Option<(usize, usize)> {
    for (s, stage) in city.stages.iter().enumerate() {
        if i < stage.lessons.len() {
            return Some((s, i));
        }
        i -= stage.lessons.len();
    }
    None
}

fn count(city: &City, t: Tab) -> usize {
    match t {
        Tab::Trials => city.courses.len(),
        Tab::Missions => city.missions.len(),
        Tab::Races => city.races.len(),
        Tab::Lessons => city.stages.iter().map(|s| s.lessons.len()).sum(),
    }
}

/// Something to press.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Press {
    Tab(Tab),
    Row(usize),
    /// Off to the start, in a trial with gear or without.
    Go(bool),
    Division(bool),
    BestGhost,
    Pacer,
    RaceGear,
    LeaveRace,
    Close,
}

#[derive(Component)]
pub struct Root;

/// At rest, a thing to press has this colour.
#[derive(Component)]
pub struct Rest(Color);

const ONE_LINE: TextLayout = TextLayout { justify: Justify::Left, linebreak: LineBreak::NoWrap };

fn level_color(l: Level) -> Color {
    match l {
        Level::Novice => GREEN,
        Level::Intermediate => CYAN,
        Level::Advanced => AMBER,
        Level::Master => Color::srgb(1.0, 0.42, 0.62),
    }
}

/// What one row says.
struct Row {
    icon: Icon,
    name: String,
    sub: String,
    level: Option<Level>,
    /// Medals to show, left to right; `None` is one still to win.
    medals: Vec<Option<Medal>>,
    right: String,
    /// Above this row, the name of the stage it begins.
    head: Option<String>,
}

fn rows(b: &Board, city: &City, profile: &Profile, trials: &Trials, session: &Session) -> Vec<Row> {
    let p = &profile.data;
    match b.tab {
        Tab::Trials => city
            .courses
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let g = b.geared || c.kit != Kit::None;
                let best = trials.best.get(i).map_or(0, |r| r[g as usize].ms);
                Row {
                    icon: match c.kit {
                        Kit::None => Icon::Watch,
                        Kit::Glider => Icon::Wing,
                        _ => Icon::Hook,
                    },
                    name: c.name.into(),
                    sub: c.district.name().into(),
                    level: Some(c.level),
                    medals: [false, true].into_iter().filter(|g| *g || c.kit == Kit::None).map(|g| p.medal(&trial_key(city.seed, c.name, g))).collect(),
                    right: if best > 0 { format_ms(best) } else { "-".into() },
                    head: None,
                }
            })
            .collect(),
        Tab::Missions => city
            .missions
            .iter()
            .map(|m| Row { icon: kind_icon(m.kind), name: m.name.into(), sub: format!("{}, {}", m.kind.name(), m.district.name()), level: Some(m.level), medals: vec![p.medal(&mission_key(city.seed, m.name))], right: String::new(), head: None })
            .collect(),
        Tab::Races => city
            .races
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let there = session.races.get(&(i as u8)).map_or(0, |r| r.racers.len());
                Row { icon: Icon::Flag, name: c.name.into(), sub: c.district.name().into(), level: Some(c.level), medals: vec![p.medal(&race_key(city.seed, c.name))], right: if there > 0 { format!("{there} waiting") } else { String::new() }, head: None }
            })
            .collect(),
        Tab::Lessons => city
            .stages
            .iter()
            .flat_map(|s| {
                s.lessons.iter().enumerate().map(|(k, l)| {
                    let done = p.medal(&lesson_key(s.name, l.title)).is_some();
                    Row { icon: if done { Icon::Tick } else { Icon::Cap }, name: l.title.into(), sub: String::new(), level: None, medals: vec![], right: if done { "learnt".into() } else { String::new() }, head: (k == 0).then(|| s.name.to_uppercase()) }
                })
            })
            .collect(),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn build(
    mut commands: Commands,
    menu: Res<Menu>,
    mut board: ResMut<Board>,
    (city, profile, trials, session, racing, contest): (Res<CityRes>, Res<Profile>, Res<Trials>, Res<Session>, Res<Racing>, Res<Contest>),
    (settings, icons): (Res<Settings>, Res<Icons>),
    old: Query<Entity, With<Root>>,
) {
    let open = menu.page == Page::Board;
    if !open {
        if !board.built.is_empty() {
            board.bypass_change_detection().built.clear();
            old.iter().for_each(|e| commands.entity(e).despawn());
        }
        return;
    }
    let c = &city.city;
    let top = session.boards.get(&(board.at() as u8, board.geared));
    // Everything that shows, in short: built again when any of it changes.
    let key = format!(
        "{:?} {} {} {:?} {:?} {} {:?} {:?} {:?} {}",
        board.tab, board.at(), board.geared, top, session.races, profile.data.medals.len() * 7 + profile.data.medals.values().map(|m| *m as usize).sum::<usize>(), settings.gameplay.pacer, settings.gameplay.best_ghost, racing.mine, trials.best.iter().flatten().map(|r| r.ms as u64).sum::<u64>()
    );
    if board.built == key {
        return;
    }
    board.bypass_change_detection().built = key;
    old.iter().for_each(|e| commands.entity(e).despawn());
    let b = &*board;
    let list = rows(b, c, &profile, &trials, &session);
    let dense = b.tab == Tab::Lessons;
    let button = |w: Val, h: f32| Node { width: w, height: px(h), align_items: AlignItems::Center, justify_content: JustifyContent::Center, padding: UiRect::horizontal(px(16)), column_gap: px(9), border_radius: BorderRadius::all(px(8)), border: UiRect::all(px(1)), ..default() };
    commands
        .spawn((
            Root,
            GlobalZIndex(10),
            Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), flex_direction: FlexDirection::Column, align_items: AlignItems::Center, padding: UiRect::axes(px(56), px(30)), ..default() },
            BackgroundColor(PAGE),
        ))
        .with_children(|p| {
            // Title, pages, and what has been won.
            p.spawn(Node { width: px(1560), max_width: percent(100), justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::FlexEnd, ..default() }).with_children(|p| {
                p.spawn(Node { flex_direction: FlexDirection::Column, ..default() }).with_children(|p| {
                    p.spawn((Node { width: px(46), height: px(3), margin: UiRect::bottom(px(6)), ..default() }, BackgroundColor(ORANGE)));
                    p.spawn((Text::new(b.tab.title()), ONE_LINE, text(44.0, 600, PALE)));
                });
                p.spawn(Node { column_gap: px(8), align_items: AlignItems::Center, ..default() }).with_children(|p| {
                    for t in Tab::ALL {
                        let on = t == b.tab;
                        let rest = if on { ORANGE.with_alpha(0.20) } else { GLASS };
                        p.spawn((Press::Tab(t), Hovered(false), Rest(rest), button(auto(), 42.0), BackgroundColor(rest), BorderColor::all(if on { ORANGE } else { HAIR }))).with_children(|p| {
                            p.spawn(icons.at(t.icon(), 20.0, if on { PALE } else { DIM }));
                            p.spawn((Text::new(t.name()), ONE_LINE, text(18.0, 600, if on { PALE } else { DIM }), Pickable::IGNORE));
                            if let Some(a) = t.key() {
                                p.spawn((Text::new(format!("[{}]", settings.binds.short(a))), ONE_LINE, text(15.0, 600, FAINT), Pickable::IGNORE));
                            }
                        });
                    }
                    p.spawn((Press::Close, Hovered(false), Rest(GLASS), BackgroundColor(GLASS), BorderColor::all(HAIR), Node { margin: UiRect::left(px(14)), ..button(auto(), 42.0) })).with_child((Text::new("Close  [Esc]"), ONE_LINE, text(17.0, 600, DIM), Pickable::IGNORE));
                });
            });
            p.spawn(rule(false)).insert(Node { width: px(1560), max_width: percent(100), height: px(1), margin: UiRect::vertical(px(12)), ..default() });
            p.spawn(Node { width: px(1560), max_width: percent(100), flex_grow: 1.0, min_height: px(0), column_gap: px(34), ..default() }).with_children(|p| {
                // The list.
                p.spawn(Node { width: percent(55), flex_direction: FlexDirection::Column, row_gap: px(if dense { 2 } else { 4 }), ..default() }).with_children(|p| {
                    for (i, r) in list.iter().enumerate() {
                        if let Some(h) = &r.head {
                            p.spawn((Text::new(h), ONE_LINE, text(14.0, 700, FAINT), Node { margin: UiRect::new(px(14), px(0), px(if i > 0 { 7 } else { 0 }), px(2)), ..default() }));
                        }
                        row(p, i, r, i == b.at(), dense, &icons);
                    }
                });
                // What is chosen.
                let (node, back, edge) = crate::ui::panel(30.0, 24.0, 8.0);
                p.spawn((Node { width: percent(45), align_self: AlignSelf::FlexStart, ..node }, back, edge)).with_children(|p| {
                    let detail = Detail { b, c, profile: &profile, trials: &trials, session: &session, racing: &racing, contest: &contest, settings: &settings, icons: &icons };
                    match b.tab {
                        Tab::Trials => detail.trial(p),
                        Tab::Missions => detail.mission(p),
                        Tab::Races => detail.race(p),
                        Tab::Lessons => detail.lesson(p),
                    }
                });
            });
        });
}

fn row(p: &mut ChildSpawnerCommands, i: usize, r: &Row, on: bool, dense: bool, icons: &Icons) {
    let rest = if on { GLASS.with_alpha(0.13) } else { Color::NONE };
    p.spawn((
        Press::Row(i),
        Hovered(false),
        Rest(rest),
        Node { width: percent(100), height: px(if dense { 34 } else { 49 }), padding: UiRect::horizontal(px(14)), column_gap: px(14), align_items: AlignItems::Center, border: UiRect::left(px(3)), border_radius: BorderRadius::right(px(8)), ..default() },
        BorderColor::all(if on { ORANGE } else { Color::NONE }),
        BackgroundColor(rest),
    ))
    .with_children(|p| {
        p.spawn(icons.at(r.icon, if dense { 19.0 } else { 25.0 }, if on { ORANGE } else { DIM }));
        p.spawn((Node { flex_direction: FlexDirection::Column, flex_grow: 1.0, ..default() }, Pickable::IGNORE)).with_children(|p| {
            p.spawn((Text::new(&r.name), ONE_LINE, text(if dense { 19.0 } else { 21.0 }, 600, if on { Color::WHITE } else { PALE }), Pickable::IGNORE));
            if !r.sub.is_empty() {
                p.spawn((Text::new(&r.sub), ONE_LINE, text(14.0, 500, FAINT), Pickable::IGNORE));
            }
        });
        if let Some(l) = r.level {
            p.spawn((Node { width: px(112), ..default() }, Pickable::IGNORE)).with_child((Text::new(l.name()), ONE_LINE, text(15.0, 700, level_color(l)), Pickable::IGNORE));
        }
        if !r.medals.is_empty() {
            p.spawn((Node { width: px(56), column_gap: px(5), justify_content: JustifyContent::FlexEnd, ..default() }, Pickable::IGNORE)).with_children(|p| {
                for m in &r.medals {
                    p.spawn(icons.at(Icon::Medal, 24.0, m.map_or(PALE.with_alpha(0.14), metal)));
                }
            });
        }
        p.spawn((Node { width: px(if dense { 74 } else { 96 }), justify_content: JustifyContent::FlexEnd, ..default() }, Pickable::IGNORE)).with_child((Text::new(&r.right), ONE_LINE, text(17.0, 600, if r.right == "-" { FAINT } else { CYAN }), Pickable::IGNORE));
    });
}

struct Detail<'a> {
    b: &'a Board,
    c: &'a City,
    profile: &'a Profile,
    trials: &'a Trials,
    session: &'a Session,
    racing: &'a Racing,
    contest: &'a Contest,
    settings: &'a Settings,
    icons: &'a Icons,
}

impl Detail<'_> {
    fn head(&self, p: &mut ChildSpawnerCommands, icon: Icon, over: &str, name: &str, blurb: &str) {
        p.spawn(Node { column_gap: px(18), align_items: AlignItems::Center, ..default() }).with_children(|p| {
            p.spawn(self.icons.at(icon, 54.0, ORANGE));
            p.spawn(Node { flex_direction: FlexDirection::Column, ..default() }).with_children(|p| {
                p.spawn((Text::new(over), ONE_LINE, text(14.0, 700, FAINT)));
                p.spawn((Text::new(name), text(33.0, 600, PALE)));
            });
        });
        p.spawn((Text::new(blurb), text(18.0, 400, DIM)));
    }

    fn fact(&self, p: &mut ChildSpawnerCommands, name: &str, value: &str, color: Color) {
        p.spawn(Node { justify_content: JustifyContent::SpaceBetween, column_gap: px(20), ..default() }).with_children(|p| {
            p.spawn((Text::new(name), ONE_LINE, text(17.0, 500, FAINT)));
            p.spawn((Text::new(value), ONE_LINE, text(17.0, 600, color)));
        });
    }

    /// The four medals and what earns them.
    fn ladder(&self, p: &mut ChildSpawnerCommands, won: Option<Medal>, time: impl Fn(Medal) -> String) {
        p.spawn(Node { width: percent(100), justify_content: JustifyContent::SpaceBetween, margin: UiRect::vertical(px(8)), ..default() }).with_children(|p| {
            for m in Medal::ALL {
                let has = won.is_some_and(|w| w >= m);
                p.spawn(Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: px(2), ..default() }).with_children(|p| {
                    p.spawn(self.icons.at(Icon::Medal, 46.0, metal(m).with_alpha(if has { 1.0 } else { 0.30 })));
                    p.spawn((Text::new(m.name()), ONE_LINE, text(14.0, 600, if has { metal(m) } else { FAINT })));
                    p.spawn((Text::new(time(m)), ONE_LINE, text(17.0, 600, if has { PALE } else { DIM })));
                });
            }
        });
    }

    fn press(&self, p: &mut ChildSpawnerCommands, what: Press, icon: Option<Icon>, label: &str, strong: bool) {
        let rest = if strong { ORANGE.with_alpha(0.88) } else { GLASS };
        p.spawn((
            what,
            Hovered(false),
            Rest(rest),
            Node { flex_grow: 1.0, height: px(if strong { 52 } else { 40 }), align_items: AlignItems::Center, justify_content: JustifyContent::Center, column_gap: px(10), padding: UiRect::horizontal(px(14)), border_radius: BorderRadius::all(px(8)), border: UiRect::all(px(1)), ..default() },
            BackgroundColor(rest),
            BorderColor::all(if strong { ORANGE } else { HAIR }),
        ))
        .with_children(|p| {
            let ink = if strong { Color::WHITE } else { DIM };
            if let Some(i) = icon {
                p.spawn(self.icons.at(i, if strong { 24.0 } else { 18.0 }, ink));
            }
            p.spawn((Text::new(label), ONE_LINE, text(if strong { 21.0 } else { 16.0 }, 600, ink), Pickable::IGNORE));
        });
    }

    fn line(&self, p: &mut ChildSpawnerCommands, make: impl FnOnce(&mut ChildSpawnerCommands)) {
        p.spawn(Node { width: percent(100), column_gap: px(10), margin: UiRect::top(px(5)), ..default() }).with_children(make);
    }

    fn trial(&self, p: &mut ChildSpawnerCommands) {
        let i = self.b.at().min(self.c.courses.len() - 1);
        let k = &self.c.courses[i];
        let kit = k.kit != Kit::None;
        let g = self.b.geared || kit;
        self.head(p, if kit { Icon::Hook } else { Icon::Watch }, &format!("{}   {}", k.level.name().to_uppercase(), k.district.name().to_uppercase()), k.name, k.blurb);
        let long: f32 = k.gates.windows(2).map(|w| w[0].distance(w[1])).sum();
        self.fact(p, "Length", &format!("{long:.0} m, {} rings", k.gates.len() - 1), PALE);
        self.fact(p, "Needs", if kit { k.kit.name() } else { "Nothing at all" }, if kit { AMBER } else { PALE });
        self.line(p, |p| {
            for (geared, name) in [(false, "Gearless"), (true, "Geared")] {
                if geared || !kit {
                    let on = g == geared;
                    let rest = if on { CYAN.with_alpha(0.16) } else { GLASS };
                    p.spawn((Press::Division(geared), Hovered(false), Rest(rest), Node { flex_grow: 1.0, height: px(34), align_items: AlignItems::Center, justify_content: JustifyContent::Center, border_radius: BorderRadius::all(px(7)), border: UiRect::all(px(1)), ..default() }, BackgroundColor(rest), BorderColor::all(if on { CYAN } else { HAIR })))
                        .with_child((Text::new(name), ONE_LINE, text(16.0, 700, if on { CYAN } else { DIM }), Pickable::IGNORE));
                }
            }
        });
        let par = self.contest.paces.courses.get(i).and_then(|r| r.as_ref()).map(|r| r.ms);
        self.ladder(p, self.profile.data.medal(&trial_key(self.c.seed, k.name, g)), |m| par.map_or("-".into(), |p| format_ms(m.time(p))));
        let best = self.trials.best.get(i).map_or(0, |r| r[g as usize].ms);
        self.fact(p, "Your best", &if best > 0 { format_ms(best) } else { "no time yet".into() }, if best > 0 { CYAN } else { FAINT });
        p.spawn((Text::new("BEST ON THIS SERVER"), ONE_LINE, text(13.0, 700, FAINT), Node { margin: UiRect::top(px(4)), ..default() }));
        match self.session.boards.get(&(i as u8, g)).filter(|t| !t.is_empty()) {
            Some(top) => {
                for (n, e) in top.iter().take(5).enumerate() {
                    self.fact(p, &format!("{}   {}", n + 1, e.name), &format_ms(e.ms), if n == 0 { AMBER } else { PALE });
                }
            }
            None => self.fact(p, "Nobody yet", "", FAINT),
        }
        self.line(p, |p| {
            self.press(p, Press::BestGhost, Some(Icon::Ghost), &format!("Best ghost: {}", if self.settings.gameplay.best_ghost { "On" } else { "Off" }), false);
            self.press(p, Press::Pacer, Some(Icon::Ghost), &format!("Pacer: {}", self.settings.gameplay.pacer.label()), false);
        });
        self.line(p, |p| {
            let label = if g { "Run it with gear" } else { "Run it gearless" };
            self.press(p, Press::Go(g), Some(Icon::Watch), label, true);
        });
    }

    fn mission(&self, p: &mut ChildSpawnerCommands) {
        let i = self.b.at().min(self.c.missions.len() - 1);
        let m = &self.c.missions[i];
        self.head(p, kind_icon(m.kind), &format!("{}   {}", m.kind.name().to_uppercase(), m.level.name().to_uppercase()), m.name, m.blurb);
        for (n, t) in m.tasks.iter().enumerate() {
            self.fact(p, &format!("{}   {}", n + 1, t.text()), "", FAINT);
        }
        let par = self.contest.paces.missions.get(i).copied().flatten().unwrap_or(300_000);
        self.fact(p, "Time", &format_ms((limit(par) * 1000.0) as u32), PALE);
        for (on, rule) in [(m.rules.gearless, "No gear"), (m.rules.unhurt, "Not a scratch"), (m.rules.off_street, "Never down in the street")] {
            if on {
                self.fact(p, "Rule", rule, AMBER);
            }
        }
        self.ladder(p, self.profile.data.medal(&mission_key(self.c.seed, m.name)), |m| format_ms(m.time(par)));
        self.unlocks(p, "mission");
        self.line(p, |p| self.press(p, Press::Go(false), Some(kind_icon(m.kind)), "Start mission", true));
    }

    /// The next colourway this sort of thing leads to.
    fn unlocks(&self, p: &mut ChildSpawnerCommands, word: &str) {
        let next = SKINS.iter().enumerate().find(|(i, s)| s.needs.is_some_and(|n| n.text().contains(word)) && !(self.profile.data.has_skin(*i) && !self.profile.data.sandbox));
        if let Some((_, s)) = next {
            let c = Color::linear_rgb(s.glow[0], s.glow[1], s.glow[2]);
            self.fact(p, &s.needs.expect("just asked").text(), s.name, c);
        }
    }

    fn race(&self, p: &mut ChildSpawnerCommands) {
        let i = self.b.at().min(self.c.races.len() - 1);
        let k = &self.c.races[i];
        self.head(p, Icon::Flag, &format!("{}   {}", k.level.name().to_uppercase(), k.district.name().to_uppercase()), k.name, k.blurb);
        let long: f32 = k.gates.windows(2).map(|w| w[0].distance(w[1])).sum();
        self.fact(p, "Length", &format!("{long:.0} m, {} rings", k.gates.len() - 1), PALE);
        let state = self.session.races.get(&(i as u8)).cloned().unwrap_or_default();
        let mine = self.racing.mine == Some(i);
        let phase = match state.phase {
            Phase::Open if state.racers.is_empty() => "Free: be the first on the grid",
            Phase::Open => "Waiting for everybody to be ready",
            Phase::Set { .. } => "About to start",
            Phase::Running { .. } => "Under way",
            Phase::Over { .. } => "Just finished",
        };
        self.fact(p, "Now", phase, if state.phase == Phase::Open { GREEN } else { AMBER });
        self.fact(p, "Gear", if state.geared { "Everybody with theirs" } else { "None, for anybody" }, PALE);
        p.spawn((Text::new("ON THE GRID"), ONE_LINE, text(13.0, 700, FAINT), Node { margin: UiRect::top(px(4)), ..default() }));
        let me = self.session.net.as_ref().map(|n| n.id);
        for (n, r) in state.racers.iter().enumerate() {
            let name = if Some(r.id) == me { "You".into() } else { self.session.name_of(r.id) };
            self.fact(p, &format!("{}   {name}", n + 1), if r.ready { "ready" } else { "not ready" }, if r.ready { GREEN } else { FAINT });
        }
        if state.racers.len() < 2 {
            self.fact(p, "Alone? Juno, Tamsin and Okoro run along", "", FAINT);
        }
        let par = self.contest.paces.races.get(i).and_then(|r| r.as_ref()).map(|r| r.ms);
        self.ladder(p, self.profile.data.medal(&race_key(self.c.seed, k.name)), |m| par.map_or("-".into(), |p| format_ms(m.time(p))));
        if mine {
            if state.racers.first().is_some_and(|r| Some(r.id) == me) {
                self.line(p, |p| self.press(p, Press::RaceGear, None, if state.geared { "Leave gear at home" } else { "Allow gear" }, false));
            }
            self.line(p, |p| {
                self.press(p, Press::LeaveRace, None, "Leave the race", false);
                self.press(p, Press::Go(false), Some(Icon::Flag), &format!("Ready  [{}]", self.settings.binds.short(Action::RaceBoard)), true);
            });
        } else {
            self.line(p, |p| self.press(p, Press::Go(false), Some(Icon::Flag), "To the starting grid", true));
        }
    }

    fn lesson(&self, p: &mut ChildSpawnerCommands) {
        let Some((s, l)) = lesson_at(self.c, self.b.at()) else { return };
        let stage = &self.c.stages[s];
        let lesson = &stage.lessons[l];
        self.head(p, Icon::Cap, &format!("{}   {} OF {}", stage.name.to_uppercase(), l + 1, stage.lessons.len()), lesson.title, stage.blurb);
        let say = shared::lessons::with_keys(lesson.say, |id| Action::from_id(id).map_or(id.into(), |a| format!("[{}]", self.settings.binds.short(a))));
        p.spawn((Text::new(say), text(18.0, 400, PALE), Node { margin: UiRect::vertical(px(6)), ..default() }));
        let done = |s: &shared::lessons::Stage| s.lessons.iter().filter(|l| self.profile.data.medal(&lesson_key(s.name, l.title)).is_some()).count();
        for s in &self.c.stages {
            let n = done(s);
            self.fact(p, s.name, &format!("{n}/{}", s.lessons.len()), if n == s.lessons.len() { GREEN } else { DIM });
        }
        self.unlocks(p, "tutorials");
        self.line(p, |p| self.press(p, Press::Go(false), Some(Icon::Cap), if l == 0 { "Start this stage" } else { "Start here" }, true));
    }
}

/// Light up what the pointer is over.
pub fn hover(mut q: Query<(&Hovered, &Rest, &mut BackgroundColor)>) {
    for (h, r, mut b) in &mut q {
        let a = r.0.alpha();
        let want = if !h.0 { r.0 } else if a > 0.5 { r.0.with_alpha(1.0) } else { HOT };
        b.set_if_neq(BackgroundColor(want));
    }
}

#[allow(clippy::too_many_arguments)]
pub fn input(
    mut commands: Commands,
    mut menu: ResMut<Menu>,
    mut board: ResMut<Board>,
    mut stage: Stage,
    (mut settings, args, sounds): (ResMut<Settings>, Res<Args>, Res<Sounds>),
    (mouse, mut keys): (Res<ButtonInput<MouseButton>>, MessageReader<KeyboardInput>),
    presses: Query<(&Press, &Hovered)>,
) {
    if menu.page != Page::Board {
        keys.clear();
        return;
    }
    let mut what = presses.iter().find(|(_, h)| h.0).map(|(p, _)| *p).filter(|_| mouse.just_pressed(MouseButton::Left));
    let n = count(&stage.city.city, board.tab);
    let volume = settings.audio.master * settings.audio.sfx;
    for k in keys.read().filter(|k| k.state.is_pressed()) {
        let at = board.at();
        match k.key_code {
            KeyCode::ArrowDown => what = Some(Press::Row((at + 1) % n)),
            KeyCode::ArrowUp => what = Some(Press::Row((at + n - 1) % n)),
            KeyCode::ArrowRight | KeyCode::ArrowLeft => {
                let t = board.tab as usize + if k.key_code == KeyCode::ArrowRight { 1 } else { 3 };
                what = Some(Press::Tab(Tab::ALL[t % 4]));
            }
            KeyCode::Enter | KeyCode::NumpadEnter if !k.repeat => what = Some(Press::Go(board.geared)),
            KeyCode::Escape if !k.repeat => what = Some(Press::Close),
            _ => {}
        }
    }
    let Some(what) = what else { return };
    play(&mut commands, &sounds, if matches!(what, Press::Go(_)) { Sfx::Confirm } else { Sfx::Tick }, volume, 1.0);
    match what {
        Press::Close => menu.open(Page::Closed),
        Press::Tab(t) => board.turn_to(t),
        Press::Row(i) => board.choose(i),
        Press::Division(g) => board.geared = g,
        Press::BestGhost => {
            settings.gameplay.best_ghost = !settings.gameplay.best_ghost;
            save(&settings, &args);
        }
        Press::Pacer => {
            let i = Pacer::ALL.iter().position(|p| *p == settings.gameplay.pacer).unwrap_or(0);
            settings.gameplay.pacer = Pacer::ALL[(i + 1) % Pacer::ALL.len()];
            save(&settings, &args);
        }
        Press::RaceGear => {
            let geared = stage.racing.state(&stage.session).is_some_and(|s| s.geared);
            if let Some(net) = &mut stage.session.net {
                net.race(shared::protocol::RaceAsk::Geared(!geared));
            }
        }
        Press::LeaveRace => stage.table().clear(),
        Press::Go(geared) => {
            let i = board.at().min(n - 1);
            let now = match board.tab {
                Tab::Trials => Now::Trial(i, geared || stage.city.city.courses[i].kit != Kit::None),
                Tab::Missions => Now::Mission(i),
                Tab::Races if stage.racing.mine == Some(i) => {
                    let s = &mut stage;
                    s.racing.ready_key(&mut s.session);
                    menu.open(Page::Closed);
                    return;
                }
                Tab::Races => Now::Race(i),
                Tab::Lessons => match lesson_at(&stage.city.city, i) {
                    Some((s, l)) => Now::Lesson(s, l),
                    None => return,
                },
            };
            stage.table().start(now);
            menu.open(Page::Closed);
        }
    }
    let _ = RED;
}

/// From the main menu straight to a page, once there is a game around it.
pub fn arrive(mut board: ResMut<Board>, mut menu: ResMut<Menu>) {
    if let Some(t) = board.wanted.take() {
        board.turn_to(t);
        menu.open(Page::Board);
    }
}
