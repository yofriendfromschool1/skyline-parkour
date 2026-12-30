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
use crate::ui::{AMBER, CLEAR, CYAN, DIM, FAINT, GLASS, GREEN, Glide, HAIR, HOT, Leaf, ONE_LINE, ORANGE, PALE, ROUND, SNUG, card, key_cap, micro, rule, tag};
use bevy::input::keyboard::KeyboardInput;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::text::LetterSpacing;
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

    /// What the page is for, over its title.
    fn over(self) -> &'static str {
        match self {
            Self::Trials => "AGAINST THE CLOCK",
            Self::Missions => "JOBS ACROSS THE CITY",
            Self::Races => "AGAINST EVERYBODY",
            Self::Lessons => "LEARN THE ROOFS",
        }
    }

    /// What its list is of.
    fn list(self) -> &'static str {
        match self {
            Self::Trials => "COURSE",
            Self::Missions => "MISSION",
            Self::Races => "RACE",
            Self::Lessons => "LESSON",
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

    pub fn icon(self) -> Icon {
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

/// Ground and edge of a thing to press, while the pointer is elsewhere.
#[derive(Component)]
pub struct Rest(Color, Color);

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
                    sub: city.district_name(c.district).into(),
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
            .map(|m| Row { icon: kind_icon(m.kind), name: m.name.into(), sub: format!("{}, {}", m.kind.name(), city.district_name(m.district)), level: Some(m.level), medals: vec![p.medal(&mission_key(city.seed, m.name))], right: String::new(), head: None })
            .collect(),
        Tab::Races => city
            .races
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let there = session.races.get(&(i as u8)).map_or(0, |r| r.racers.len());
                Row { icon: Icon::Flag, name: c.name.into(), sub: city.district_name(c.district).into(), level: Some(c.level), medals: vec![p.medal(&race_key(city.seed, c.name))], right: if there > 0 { format!("{there} waiting") } else { String::new() }, head: None }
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
            old.iter().for_each(|e| commands.entity(e).try_despawn());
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
    old.iter().for_each(|e| commands.entity(e).try_despawn());
    let b = &*board;
    let list = rows(b, c, &profile, &trials, &session);
    let dense = b.tab == Tab::Lessons;
    const WIDE: f32 = 1640.0;
    commands
        .spawn((
            Root,
            Leaf(Vec2::new(0.0, 22.0)),
            GlobalZIndex(10),
            Node { position_type: PositionType::Absolute, left: px(-14), right: px(-14), top: px(-14), bottom: px(-14), flex_direction: FlexDirection::Column, align_items: AlignItems::Center, padding: UiRect::axes(px(70), px(44)), ..default() },
            MaterialNode(crate::glass::PAGE),
        ))
        .with_children(|p| {
            // Title, pages, and the way out.
            let reborn_ui = settings.gameplay.mode == shared::GameMode::Reborn;
            let accent = if reborn_ui { crate::ui::REBORN_CRIMSON } else { ORANGE };
            let accent_hi = if reborn_ui { crate::ui::REBORN_CYAN } else { ORANGE.mix(&Color::WHITE, 0.18) };
            let round = if reborn_ui { crate::ui::REBORN_ROUND } else { ROUND };
            let snug = if reborn_ui { crate::ui::REBORN_ROUND } else { SNUG };
            p.spawn(Node { width: px(WIDE), max_width: percent(100), justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::FlexEnd, ..default() }).with_children(|p| {
                p.spawn(Node { flex_direction: FlexDirection::Column, ..default() }).with_children(|p| {
                    p.spawn(Node { column_gap: px(12), align_items: AlignItems::Center, ..default() }).with_children(|p| {
                        p.spawn((Node { width: px(if reborn_ui { 42.0 } else { 34.0 }), height: px(3), border_radius: BorderRadius::MAX, ..default() }, BackgroundColor(accent)));
                        p.spawn((Text::new(b.tab.over()), micro(13.0, accent_hi)));
                    });
                    p.spawn((Text::new(b.tab.title()), ONE_LINE, text(50.0, 700, PALE), LetterSpacing::Px(1.2)));
                });
                p.spawn(Node { column_gap: px(18), align_items: AlignItems::Center, margin: UiRect::bottom(px(8)), ..default() }).with_children(|p| {
                    // The four pages, as one row of keys in a groove.
                    p.spawn((Node { padding: UiRect::all(px(5)), column_gap: px(4), border: UiRect::all(px(1)), border_radius: BorderRadius::all(px(round)), ..default() }, BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.30)), BorderColor::all(if reborn_ui { crate::ui::REBORN_HAIR } else { HAIR.with_alpha(0.10) }))).with_children(|p| {
                        for t in Tab::ALL {
                            let on = t == b.tab;
                            let (rest, rim) = if on { (accent.with_alpha(0.92), accent_hi) } else { (CLEAR, CLEAR) };
                            p.spawn((Press::Tab(t), Hovered(false), Rest(rest, rim), Node { height: px(42), padding: UiRect::horizontal(px(16)), column_gap: px(10), align_items: AlignItems::Center, border: UiRect::all(px(1)), border_radius: BorderRadius::all(px(snug)), ..default() }, Glide::at(rest, rim))).with_children(|p| {
                                p.spawn(icons.at(t.icon(), 19.0, if on { Color::WHITE } else { DIM }));
                                p.spawn((Text::new(t.name()), ONE_LINE, text(18.0, 600, if on { Color::WHITE } else { DIM }), Pickable::IGNORE));
                                if let Some(a) = t.key() {
                                    p.spawn((Text::new(settings.binds.short(a)), micro(13.0, if on { Color::WHITE } else { FAINT })));
                                }
                            });
                        }
                    });
                    p.spawn((Press::Close, Hovered(false), Rest(GLASS, HAIR), Glide::at(GLASS, HAIR), Node { height: px(42), padding: UiRect::new(px(16), px(8), px(0), px(0)), column_gap: px(12), align_items: AlignItems::Center, border: UiRect::all(px(1)), border_radius: BorderRadius::all(px(SNUG)), ..default() })).with_children(|p| {
                        p.spawn((Text::new("Close"), ONE_LINE, text(18.0, 600, DIM), Pickable::IGNORE));
                        key_cap(p, "Esc", 13.0, DIM);
                    });
                });
            });
            p.spawn(rule(false)).try_insert(Node { width: px(WIDE), max_width: percent(100), height: px(1), margin: UiRect::new(px(0), px(0), px(12), px(18)), ..default() });
            p.spawn(Node { width: px(WIDE), max_width: percent(100), flex_grow: 1.0, min_height: px(0), column_gap: px(30), align_items: AlignItems::FlexStart, ..default() }).with_children(|p| {
                // The list.
                p.spawn(Node { width: percent(56), flex_direction: FlexDirection::Column, row_gap: px(if dense { 2 } else { 3 }), ..default() }).with_children(|p| {
                    if !dense {
                        let medals = if b.tab == Tab::Trials { "GEARLESS / GEARED" } else { "MEDAL" };
                        p.spawn((Node { width: percent(100), height: px(26), padding: UiRect::new(px(17), px(16), px(0), px(6)), column_gap: px(14), align_items: AlignItems::Center, ..default() }, Pickable::IGNORE)).with_children(|p| {
                            p.spawn((Node { flex_grow: 1.0, ..default() }, Pickable::IGNORE)).with_child((Text::new(b.tab.list()), micro(12.0, FAINT)));
                            p.spawn((Node { width: px(LEVEL), ..default() }, Pickable::IGNORE)).with_child((Text::new("DIFFICULTY"), micro(12.0, FAINT)));
                            p.spawn((Node { width: px(MEDALS), justify_content: JustifyContent::Center, ..default() }, Pickable::IGNORE)).with_child((Text::new(medals), micro(12.0, FAINT)));
                            p.spawn((Node { width: px(LAST), justify_content: JustifyContent::FlexEnd, ..default() }, Pickable::IGNORE)).with_child((Text::new(match b.tab { Tab::Trials => "YOUR BEST", Tab::Races => "ON THE GRID", _ => "" }), micro(12.0, FAINT)));
                        });
                    }
                    let compact = list.len() > 16;
                    let dense = dense || compact;
                    let row_h = if compact { 33.0 } else if dense { 36.0 } else { 51.0 };
                    for (i, r) in list.iter().enumerate() {
                        if let Some(h) = &r.head {
                            p.spawn((Text::new(h), micro(13.0, CYAN))).try_insert(Node { margin: UiRect::new(px(17), px(0), px(if i > 0 { 12 } else { 0 }), px(4)), ..default() });
                        }
                        row(p, i, r, i == b.at(), dense, compact, row_h, &icons);
                    }
                });
                // What is chosen.
                p.spawn((Node { flex_grow: 1.0, flex_basis: px(0), padding: UiRect::axes(px(32), px(28)), flex_direction: FlexDirection::Column, row_gap: px(9), border_radius: BorderRadius::all(px(ROUND)), ..default() }, card())).with_children(|p| {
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

/// Widths of the columns after the name.
const LEVEL: f32 = 138.0;
const MEDALS: f32 = 140.0;
const LAST: f32 = 104.0;

/// A place for a medal: the medal itself on its glow, or the empty ring it will hang in.
fn badge(p: &mut ChildSpawnerCommands, m: Option<Medal>, size: f32, icons: &Icons) {
    p.spawn((
        Node { width: px(size), height: px(size), align_items: AlignItems::Center, justify_content: JustifyContent::Center, border: UiRect::all(px(1.5)), border_radius: BorderRadius::MAX, flex_shrink: 0.0, ..default() },
        BackgroundColor(m.map_or(Color::NONE, |m| metal(m).with_alpha(0.17))),
        BorderColor::all(m.map_or(HAIR.with_alpha(0.20), |m| metal(m).with_alpha(0.75))),
        Pickable::IGNORE,
    ))
    .with_children(|p| {
        if let Some(m) = m {
            p.spawn(icons.at(Icon::Medal, size * 0.66, metal(m)));
        }
    });
}

fn row(p: &mut ChildSpawnerCommands, i: usize, r: &Row, on: bool, dense: bool, compact: bool, row_h: f32, icons: &Icons) {
    let (rest, rim) = if on { (GLASS.with_alpha(0.13), ORANGE) } else { (CLEAR, ORANGE.with_alpha(0.0)) };
    p.spawn((
        Press::Row(i),
        Hovered(false),
        Rest(rest, rim),
        Node { width: percent(100), height: px(row_h), padding: UiRect::new(px(14), px(16), px(0), px(0)), column_gap: px(14), align_items: AlignItems::Center, border: UiRect::left(px(3)), border_radius: BorderRadius::right(px(SNUG)), ..default() },
        Glide::at(rest, rim),
    ))
    .with_children(|p| {
        p.spawn(icons.at(r.icon, if dense { 19.0 } else { 25.0 }, if on { ORANGE } else { DIM }));
        p.spawn((Node { flex_direction: FlexDirection::Column, flex_grow: 1.0, ..default() }, Pickable::IGNORE)).with_children(|p| {
            p.spawn((Text::new(&r.name), ONE_LINE, text(if dense { 18.0 } else { 21.0 }, 600, if on { Color::WHITE } else { PALE }), Pickable::IGNORE));
            if !r.sub.is_empty() && !compact {
                p.spawn((Text::new(&r.sub), ONE_LINE, text(14.5, 500, FAINT), Pickable::IGNORE));
            }
        });
        if let Some(l) = r.level {
            p.spawn((Node { width: px(LEVEL), ..default() }, Pickable::IGNORE)).with_children(|p| tag(p, l.name(), level_color(l)));
        }
        if !r.medals.is_empty() {
            p.spawn((Node { width: px(MEDALS), column_gap: px(8), justify_content: JustifyContent::Center, ..default() }, Pickable::IGNORE)).with_children(|p| r.medals.iter().for_each(|m| badge(p, *m, 28.0, icons)));
        }
        p.spawn((Node { width: px(LAST), justify_content: JustifyContent::FlexEnd, ..default() }, Pickable::IGNORE)).with_child((Text::new(&r.right), ONE_LINE, text(18.0, 600, if r.right == "-" { FAINT } else { CYAN }), Pickable::IGNORE));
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
    fn head(&self, p: &mut ChildSpawnerCommands, icon: Icon, over: &str, name: &str, blurb: &str, level: Option<Level>) {
        p.spawn(Node { column_gap: px(20), align_items: AlignItems::Center, ..default() }).with_children(|p| {
            p.spawn((Node { width: px(72), height: px(72), align_items: AlignItems::Center, justify_content: JustifyContent::Center, border: UiRect::all(px(1)), border_radius: BorderRadius::all(px(ROUND)), flex_shrink: 0.0, ..default() }, BackgroundColor(ORANGE.with_alpha(0.13)), BorderColor::all(ORANGE.with_alpha(0.45)))).with_child(self.icons.at(icon, 40.0, ORANGE));
            p.spawn(Node { flex_direction: FlexDirection::Column, flex_grow: 1.0, ..default() }).with_children(|p| {
                p.spawn((Text::new(over), micro(13.0, FAINT)));
                p.spawn((Text::new(name), text(33.0, 700, PALE)));
            });
            if let Some(l) = level {
                p.spawn(Node { align_self: AlignSelf::FlexStart, ..default() }).with_children(|p| tag(p, l.name(), level_color(l)));
            }
        });
        p.spawn((Text::new(blurb), text(18.5, 400, DIM), Node { margin: UiRect::vertical(px(5)), ..default() }));
    }

    fn fact(&self, p: &mut ChildSpawnerCommands, name: &str, value: &str, color: Color) {
        p.spawn(Node { justify_content: JustifyContent::SpaceBetween, column_gap: px(20), ..default() }).with_children(|p| {
            p.spawn((Text::new(name), ONE_LINE, text(17.5, 500, FAINT)));
            p.spawn((Text::new(value), ONE_LINE, text(17.5, 600, color)));
        });
    }

    /// The name of a part of the card, over a line.
    fn part(&self, p: &mut ChildSpawnerCommands, name: &str) {
        p.spawn(Node { margin: UiRect::new(px(0), px(0), px(8), px(1)), column_gap: px(12), align_items: AlignItems::Center, ..default() }).with_children(|p| {
            p.spawn((Text::new(name), micro(12.5, FAINT)));
            p.spawn(rule(false)).try_insert(Node { height: px(1), flex_grow: 1.0, ..default() });
        });
    }

    /// The four medals and what earns them.
    fn ladder(&self, p: &mut ChildSpawnerCommands, won: Option<Medal>, time: impl Fn(Medal) -> String) {
        p.spawn(Node { width: percent(100), column_gap: px(8), margin: UiRect::vertical(px(6)), ..default() }).with_children(|p| {
            for m in Medal::ALL {
                let has = won.is_some_and(|w| w >= m);
                let c = metal(m);
                p.spawn((
                    Node { flex_grow: 1.0, flex_basis: px(0), padding: UiRect::vertical(px(12)), flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: px(3), border: UiRect::all(px(1)), border_radius: BorderRadius::all(px(SNUG)), ..default() },
                    BackgroundColor(if has { c.with_alpha(0.13) } else { Color::srgba(0.0, 0.0, 0.0, 0.22) }),
                    BorderColor::all(if has { c.with_alpha(0.60) } else { HAIR.with_alpha(0.09) }),
                ))
                .with_children(|p| {
                    p.spawn(self.icons.at(Icon::Medal, 42.0, c.with_alpha(if has { 1.0 } else { 0.42 })));
                    p.spawn((Text::new(m.name().to_uppercase()), micro(12.0, if has { c } else { FAINT })));
                    p.spawn((Text::new(time(m)), ONE_LINE, text(18.0, 600, if has { PALE } else { DIM })));
                });
            }
        });
    }

    fn press(&self, p: &mut ChildSpawnerCommands, what: Press, icon: Option<Icon>, label: &str, strong: bool) {
        let (rest, rim) = if strong { (ORANGE.with_alpha(0.92), Color::srgb(1.0, 0.62, 0.36)) } else { (GLASS, HAIR) };
        p.spawn((
            what,
            Hovered(false),
            Rest(rest, rim),
            Node { flex_grow: 1.0, height: px(if strong { 56 } else { 42 }), align_items: AlignItems::Center, justify_content: JustifyContent::Center, column_gap: px(11), padding: UiRect::horizontal(px(14)), border_radius: BorderRadius::all(px(SNUG)), border: UiRect::all(px(1)), ..default() },
            Glide::at(rest, rim),
        ))
        .with_children(|p| {
            let ink = if strong { Color::WHITE } else { DIM };
            if let Some(i) = icon {
                p.spawn(self.icons.at(i, if strong { 24.0 } else { 18.0 }, ink));
            }
            p.spawn((Text::new(label), ONE_LINE, text(if strong { 22.0 } else { 16.5 }, 600, ink), Pickable::IGNORE));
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
        self.head(p, if kit { Icon::Hook } else { Icon::Watch }, &self.c.district_name(k.district).to_uppercase(), k.name, k.blurb, Some(k.level));
        let long: f32 = k.gates.windows(2).map(|w| w[0].distance(w[1])).sum();
        self.fact(p, "Length", &format!("{long:.0} m, {} rings", k.gates.len() - 1), PALE);
        self.fact(p, "Needs", if kit { k.kit.name() } else { "Nothing at all" }, if kit { AMBER } else { PALE });
        self.line(p, |p| {
            for (geared, name) in [(false, "Gearless"), (true, "Geared")] {
                if geared || !kit {
                    let on = g == geared;
                    let (rest, rim) = if on { (CYAN.with_alpha(0.16), CYAN.with_alpha(0.75)) } else { (GLASS, HAIR) };
                    p.spawn((Press::Division(geared), Hovered(false), Rest(rest, rim), Node { flex_grow: 1.0, height: px(38), align_items: AlignItems::Center, justify_content: JustifyContent::Center, border_radius: BorderRadius::all(px(SNUG)), border: UiRect::all(px(1)), ..default() }, Glide::at(rest, rim)))
                        .with_child((Text::new(name), ONE_LINE, text(17.0, 600, if on { CYAN } else { DIM }), Pickable::IGNORE));
                }
            }
        });
        let par = self.contest.paces.courses.get(i).and_then(|r| r.as_ref()).map(|r| r.ms);
        self.ladder(p, self.profile.data.medal(&trial_key(self.c.seed, k.name, g)), |m| par.map_or("-".into(), |p| format_ms(m.time(p))));
        let best = self.trials.best.get(i).map_or(0, |r| r[g as usize].ms);
        self.fact(p, "Your best", &if best > 0 { format_ms(best) } else { "no time yet".into() }, if best > 0 { CYAN } else { FAINT });
        // How far it is to the next medal.
        if let Some(par) = par.filter(|_| best > 0)
            && let Some(m) = Medal::ALL.into_iter().find(|m| m.time(par) < best)
        {
            self.fact(p, &format!("To {}", m.name().to_lowercase()), &format!("-{:.3} s", (best - m.time(par)) as f32 / 1000.0), metal(m));
        }
        self.part(p, "BEST ON THIS SERVER");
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
        self.head(p, kind_icon(m.kind), &m.kind.name().to_uppercase(), m.name, m.blurb, Some(m.level));
        self.part(p, "WHAT TO DO");
        for (n, t) in m.tasks.iter().enumerate() {
            self.fact(p, &format!("{}   {}", n + 1, t.text()), "", PALE);
        }
        self.part(p, "RULES");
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
        self.head(p, Icon::Flag, &self.c.district_name(k.district).to_uppercase(), k.name, k.blurb, Some(k.level));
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
        self.part(p, "ON THE GRID");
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
        self.head(p, Icon::Cap, &format!("{}   {} OF {}", stage.name.to_uppercase(), l + 1, stage.lessons.len()), lesson.title, stage.blurb, None);
        let say = shared::lessons::with_keys(lesson.say, |id| Action::from_id(id).map_or(id.into(), |a| format!("[{}]", self.settings.binds.short(a))));
        p.spawn((Text::new(say), text(18.0, 400, PALE), Node { margin: UiRect::vertical(px(6)), ..default() }));
        self.part(p, "PROGRESS");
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
pub fn hover(mut q: Query<(&Hovered, &Rest, &mut Glide)>) {
    for (h, r, mut to) in &mut q {
        let strong = r.0.alpha() > 0.5;
        let back = if !h.0 { r.0 } else if strong { r.0.mix(&Color::WHITE, 0.14).with_alpha(1.0) } else { r.0.mix(&HOT, 0.75).with_alpha(HOT.alpha().max(r.0.alpha())) };
        let edge = if h.0 && !strong && r.1.alpha() > 0.02 && r.1 == HAIR { HAIR.with_alpha(0.42) } else { r.1 };
        to.set_if_neq(Glide { back, edge });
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
}

/// From the main menu straight to a page, once there is a game around it.
pub fn arrive(mut board: ResMut<Board>, mut menu: ResMut<Menu>) {
    if let Some(t) = board.wanted.take() {
        board.turn_to(t);
        menu.open(Page::Board);
    }
}
