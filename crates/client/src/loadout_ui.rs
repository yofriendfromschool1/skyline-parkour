//! Gear & Gloves: five slots with search and filters on a pane of glass, and beside it
//! the runner, turning to show every change as it is made.

use crate::audio::{Sfx, Sounds, play};
use crate::binds::Action;
use crate::hud::text;
use crate::ui::{CYAN, DIM, FAINT, GLASS, HAIR, HOT, ORANGE, PAGE, PALE, ROUND, SLATE, WELL};
use crate::menu::{Menu, Page};
use crate::player::Focus;
use crate::profile::Profile;
use crate::settings::Settings;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use shared::loadout::{ACCENTS, BackGear, CYCLES, FLOW, Glove, HipGear, Item, LeftGear, LegGear, Loadout, SKINS};
use shared::movement::{Tuning, boost_height};
use shared::progress::level_of;

#[derive(Component)]
pub struct Root;

#[derive(Component, Clone, Copy, PartialEq, Debug)]
pub enum Pick {
    Glove(Glove),
    Left(LeftGear),
    Back(BackGear),
    Leg(LegGear),
    Hip(HipGear),
    GloveSkin(usize),
    LeftSkin(usize),
    /// Hue of the custom glove and of glowing ones.
    Accent(u8),
    Glowing,
    Cycle,
    Sandbox,
    /// Show one slot only, or all of them.
    Only(Option<Slot>),
    /// Empty the search.
    Clear,
}

/// Where something is worn.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Slot {
    RightArm,
    LeftArm,
    Back,
    RightLeg,
    LeftLeg,
}

impl Slot {
    const ALL: [Self; 5] = [Self::RightArm, Self::LeftArm, Self::Back, Self::RightLeg, Self::LeftLeg];

    fn title(self) -> &'static str {
        match self {
            Self::RightArm => "RIGHT ARM",
            Self::LeftArm => "LEFT ARM",
            Self::Back => "BACK",
            Self::RightLeg => "RIGHT LEG",
            Self::LeftLeg => "LEFT LEG",
        }
    }

    /// The key that uses what is worn there.
    fn key(self) -> Option<Action> {
        Some(match self {
            Self::RightArm => Action::UseRightArmGear,
            Self::LeftArm => Action::UseLeftArmGear,
            Self::Back => Action::UseBackGear,
            Self::RightLeg => Action::UseRightLeg,
            Self::LeftLeg => Action::UseLeftLeg,
        })
    }

    fn items(self) -> Vec<Pick> {
        match self {
            Self::RightArm => Glove::ALL.iter().map(|g| Pick::Glove(*g)).collect(),
            Self::LeftArm => LeftGear::ALL.iter().map(|g| Pick::Left(*g)).collect(),
            Self::Back => BackGear::ALL.iter().map(|g| Pick::Back(*g)).collect(),
            Self::RightLeg => LegGear::ALL.iter().map(|g| Pick::Leg(*g)).collect(),
            Self::LeftLeg => HipGear::ALL.iter().map(|g| Pick::Hip(*g)).collect(),
        }
    }
}

impl Pick {
    fn slot(self) -> Option<Slot> {
        Some(match self {
            Self::Glove(_) | Self::GloveSkin(_) | Self::Accent(_) | Self::Glowing | Self::Cycle => Slot::RightArm,
            Self::Left(_) | Self::LeftSkin(_) => Slot::LeftArm,
            Self::Back(_) => Slot::Back,
            Self::Leg(_) => Slot::RightLeg,
            Self::Hip(_) => Slot::LeftLeg,
            _ => return None,
        })
    }
}

#[derive(Resource, Default)]
pub struct Screen {
    over: Option<Pick>,
    /// The locked item last clicked, to say what would open it.
    refused: Option<Pick>,
    built: bool,
    /// Only this slot, and only what has this in its name or text.
    only: Option<Slot>,
    query: String,
}

impl Screen {
    /// What the runner should be showing: whatever is being chosen.
    pub fn showing(&self) -> Option<Slot> {
        self.over.and_then(Pick::slot).or(self.only)
    }

    fn wanted(&self, p: Pick, level: u32) -> bool {
        let q = self.query.trim().to_lowercase();
        self.only.is_none_or(|s| p.slot() == Some(s)) && (q.is_empty() || {
            let (name, info) = describe(p, level);
            let all = format!("{name} {info} {}", stats(p, level)).to_lowercase();
            q.split_whitespace().all(|w| all.contains(w))
        })
    }
}

pub fn toggle(
    mut menu: ResMut<Menu>,
    focus: Res<Focus>,
    settings: Res<Settings>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
) {
    if settings.binds.just_pressed(Action::Loadout, &keys, &mouse) {
        if focus.game || menu.page == Page::Pause {
            menu.open(Page::Loadout);
        } else if menu.page == Page::Loadout {
            menu.open(Page::Closed);
        }
    }
}

/// What a piece does, in numbers the controller really uses.
fn stats(p: Pick, level: u32) -> String {
    let tune = Tuning::default();
    match p {
        Pick::Glove(g) => {
            let (climb, run) = g.power(level);
            match g {
                Glove::AnchorHook => format!("Swing, {:.0} m", tune.tether_range),
                _ => format!("WCP {climb:.0}  WRP {run:.0}"),
            }
        }
        Pick::Left(left) => match left {
            LeftGear::None => "Skill only".into(),
            LeftGear::Tether => format!("Reach {:.0} m", tune.tether_range),
            LeftGear::Pulse => format!("{} x {:.1} m/s", tune.pulse_charges, tune.pulse_push),
            LeftGear::Grappler => format!("{:.1} to {:.1} m, once", tune.hook_range, tune.hook_range_max),
            LeftGear::MagRail | LeftGear::Clamp => "Wallrun +50%".into(),
            LeftGear::IceAxe => format!("3 throws, {:.0} m", tune.axe_range),
            LeftGear::Redirector => "Once in midair".into(),
        },
        Pick::Back(back) => match back {
            BackGear::None => "No extras".into(),
            BackGear::ZipPack => format!("{} cables, {:.0} m", shared::protocol::MAX_LINES, tune.line_max),
            BackGear::Springs => format!("{} pads, {:.0} m up", shared::protocol::MAX_SPRINGS, tune.spring_pad.powi(2) / (2.0 * tune.gravity_up)),
            BackGear::Glider => format!("{:.0} s of glide", tune.glide_time),
            BackGear::Wingsuit => format!("{:.0} s of flight", tune.wing_time),
            BackGear::Overdrive => format!("{:.0} s in, wait {:.0}-{:.0} s", tune.overdrive_time, tune.overdrive_cd_min, tune.overdrive_cd),
            BackGear::Resetter => "Once per airtime".into(),
            BackGear::Sword => format!("Phase every {:.0} s", tune.phase_cd),
            BackGear::Deck => format!("Rides at {:.0} m/s", tune.deck_speed),
            BackGear::Uncapper => format!("{:.0} m/s or no limit", tune.speed_cap),
        },
        Pick::Leg(leg) => match leg {
            LegGear::None => "No extras".into(),
            LegGear::Impact => format!("Falls {:.0} m shorter", Loadout { leg, ..default() }.perks(level).landing),
            LegGear::Thrusters => "Once in midair".into(),
            LegGear::Phase => format!("{:.0} m, every {:.0} s", tune.blink_range, tune.blink_cd),
            LegGear::Scope => "x2 to x14".into(),
            LegGear::Radio => format!("{} stations", shared::movement::STATIONS),
        },
        Pick::Hip(hip) => match hip {
            HipGear::None => "No extras".into(),
            HipGear::Can if tune.can_heal >= 100.0 => "Full health, or a hop".into(),
            HipGear::Can => format!("+{:.0} health, or a hop", tune.can_heal),
            HipGear::CyberLeg => format!("{:.0} m straight up", tune.upshift),
        },
        _ => String::new(),
    }
}

/// Name, flow it costs and the level that opens it.
fn card(p: Pick) -> (&'static str, u32, u32) {
    fn of(i: impl Item) -> (&'static str, u32, u32) {
        (i.name(), i.hindrance(), i.level())
    }
    match p {
        Pick::Glove(g) => of(g),
        Pick::Left(g) => of(g),
        Pick::Back(g) => of(g),
        Pick::Leg(g) => of(g),
        Pick::Hip(g) => of(g),
        _ => ("", 0, 1),
    }
}

/// Name and one line about whatever is under the pointer.
fn describe(p: Pick, level: u32) -> (String, String) {
    let about = |text: &str| (card(p).0.to_string(), text.to_string());
    match p {
        Pick::Glove(g) => {
            let tune = Tuning::default();
            let k = Loadout { glove: g, ..default() }.perks(level);
            let boost = boost_height(&tune, tune.wcb_min, 1.2, k.climb);
            (g.name().into(), format!("{} Crisp climb boost {boost:.1} m, wallrun {:.2} s.", g.text(), tune.wallrun_time * k.wallrun))
        }
        Pick::Left(g) => about(g.text()),
        Pick::Back(g) => about(g.text()),
        Pick::Leg(g) => about(g.text()),
        Pick::Hip(g) => about(g.text()),
        Pick::GloveSkin(i) | Pick::LeftSkin(i) => {
            let s = &SKINS[i];
            let need = s.needs.map_or("Yours from the start.".to_string(), |(r, n)| {
                format!("Find {n} {} stash bag{}.", format!("{r:?}").to_lowercase(), if n == 1 { "" } else { "s" })
            });
            (s.name.into(), need)
        }
        Pick::Only(_) | Pick::Clear => default(),
        Pick::Accent(_) => ("Accent colour".into(), "Colours the Pro Custom Glove, and the light of any glove that glows.".into()),
        Pick::Glowing => ("Glowing glove".into(), "The whole glove gives off the accent colour.".into()),
        Pick::Cycle => ("Colour cycle".into(), "Runs the light through all colours, on the Twin Star Glove and everything above it.".into()),
        Pick::Sandbox => ("Sandbox".into(), "Opens every item to try. Your earned level and unlocks stay as they are.".into()),
    }
}

pub fn build(mut commands: Commands, menu: Res<Menu>, profile: Res<Profile>, settings: Res<Settings>, mut screen: ResMut<Screen>, old: Query<Entity, With<Root>>) {
    let open = menu.page == Page::Loadout;
    if screen.built == open && !(open && (profile.is_changed() || screen.is_changed())) {
        return;
    }
    // Bypass change detection for our own bookkeeping, or this never settles.
    screen.bypass_change_detection().built = open;
    for e in &old {
        commands.entity(e).despawn();
    }
    if !open {
        return;
    }
    let p = &profile.data;
    let l = p.loadout;
    let (level, k) = level_of(p.xp);
    let over = screen.over;
    let gear_level = p.gear_level();
    let (pale, faint, glass, pane) = (DIM, FAINT, GLASS, PAGE);
    let rim = |a: f32| BorderColor::all(HAIR.with_alpha(a));
    let on = p.sandbox;

    let root = commands
        .spawn((Root, GlobalZIndex(10), Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() }, Pickable::IGNORE))
        .id();
    // --- the pane with everything there is to wear ---
    let list = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(28),
                top: px(24),
                bottom: px(24),
                width: percent(65),
                padding: UiRect::axes(px(28), px(18)),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(ROUND)),
                ..default()
            },
            rim(HAIR.alpha()),
            BackgroundColor(pane),
        ))
        .with_children(|root| {
            root.spawn(Node { width: percent(100), justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::FlexEnd, ..default() }).with_children(|r| {
                r.spawn(Node { flex_direction: FlexDirection::Column, ..default() }).with_children(|r| {
                    r.spawn((Text::new("GEAR & GLOVES"), text(38.0, 600, PALE)));
                    r.spawn((Text::new(format!("Click to equip. {} or Escape goes back to the game", settings.binds.short(Action::Loadout))), text(17.0, 500, faint)));
                });
                r.spawn(Node { flex_direction: FlexDirection::Column, align_items: AlignItems::FlexEnd, row_gap: px(6), ..default() }).with_children(|r| {
                    r.spawn((Text::new(format!("{}   Level {level}", settings.player.name)), text(21.0, 600, PALE)));
                    r.spawn((Node { width: px(320), height: px(5), border_radius: BorderRadius::MAX, ..default() }, BackgroundColor(WELL)))
                        .with_child((Node { width: percent(k * 100.0), height: percent(100), border_radius: BorderRadius::MAX, ..default() }, BackgroundColor(ORANGE)));
                    r.spawn((Text::new(format!("{} XP    bags {} common  {} rare  {} epic", p.xp, p.common, p.rare, p.epic)), text(16.0, 500, faint)));
                });
            });

            // Search, one chip for each slot, and the sandbox switch.
            root.spawn(Node { width: percent(100), column_gap: px(8), align_items: AlignItems::Center, ..default() }).with_children(|r| {
                let typed = !screen.query.is_empty();
                r.spawn((
                    Node { width: px(252), height: px(40), padding: UiRect::horizontal(px(14)), align_items: AlignItems::Center, justify_content: JustifyContent::SpaceBetween, border: UiRect::all(px(1)), border_radius: BorderRadius::MAX, ..default() },
                    rim(if typed { 0.85 } else { 0.28 }),
                    BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.35)),
                ))
                .with_children(|r| {
                    r.spawn((Text::new(if typed { format!("{}_", screen.query) } else { "Type to search".into() }), text(18.0, 600, if typed { Color::WHITE } else { faint }), Pickable::IGNORE));
                    if typed {
                        r.spawn((Pick::Clear, Hovered(false), Node { width: px(24), height: px(24), align_items: AlignItems::Center, justify_content: JustifyContent::Center, border_radius: BorderRadius::MAX, ..default() }, BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.16))))
                            .with_child((Text::new("x"), text(16.0, 700, Color::WHITE), Pickable::IGNORE));
                    }
                });
                for (only, label) in std::iter::once((None, "All")).chain(Slot::ALL.into_iter().zip(["Arm R", "Arm L", "Back", "Leg R", "Leg L"]).map(|(s, l)| (Some(s), l))) {
                    let (picked, hot) = (screen.only == only, over == Some(Pick::Only(only)));
                    r.spawn((
                        Pick::Only(only),
                        Hovered(false),
                        Node { height: px(40), padding: UiRect::horizontal(px(14)), align_items: AlignItems::Center, border: UiRect::all(px(1)), border_radius: BorderRadius::MAX, ..default() },
                        if picked { BorderColor::all(CYAN) } else { rim(0.18) },
                        BackgroundColor(if picked { CYAN.with_alpha(0.24) } else if hot { HOT } else { glass }),
                    ))
                    .with_child((Text::new(label), text(17.0, 600, if picked { Color::WHITE } else { pale }), Pickable::IGNORE));
                }
                r.spawn(Node { flex_grow: 1.0, ..default() });
                r.spawn((
                    Pick::Sandbox,
                    Hovered(false),
                    Node { height: px(40), padding: UiRect::horizontal(px(14)), column_gap: px(12), align_items: AlignItems::Center, border: UiRect::all(px(1)), border_radius: BorderRadius::MAX, ..default() },
                    BorderColor::all(if over == Some(Pick::Sandbox) { Color::WHITE } else { ORANGE }),
                    BackgroundColor(ORANGE.with_alpha(if on { 0.30 } else { 0.08 })),
                ))
                .with_children(|r| {
                    r.spawn((Text::new(format!("Sandbox: Unlock All Gear   {}", if on { "ON" } else { "OFF" })), text(16.0, 600, PALE), Pickable::IGNORE));
                    // A switch: the knob sits where the state is.
                    r.spawn((
                        Node { width: px(46), height: px(23), padding: UiRect::all(px(3)), justify_content: if on { JustifyContent::FlexEnd } else { JustifyContent::FlexStart }, border_radius: BorderRadius::MAX, ..default() },
                        BackgroundColor(if on { Color::srgba(1.0, 1.0, 1.0, 0.92) } else { Color::srgba(1.0, 1.0, 1.0, 0.22) }),
                        Pickable::IGNORE,
                    ))
                    .with_child((Node { width: px(17), height: px(17), border_radius: BorderRadius::MAX, ..default() }, BackgroundColor(if on { ORANGE } else { Color::WHITE }), Pickable::IGNORE));
                });
            });

            // The cards: every slot side by side, or one of them with more to read.
            let one = |r: &mut ChildSpawnerCommands, pick: Pick, wide: bool| {
                let (have, worn) = match pick {
                    Pick::Glove(g) => (p.has(g), l.glove == g),
                    Pick::Left(g) => (p.has(g), l.left == g),
                    Pick::Back(g) => (p.has(g), l.back == g),
                    Pick::Leg(g) => (p.has(g), l.leg == g),
                    Pick::Hip(g) => (p.has(g), l.hip == g),
                    _ => (true, false),
                };
                let (name, hinder, need) = card(pick);
                let hot = over == Some(pick);
                let dim = Color::srgba(0.8, 0.86, 0.92, 0.45);
                r.spawn((
                    pick,
                    Hovered(false),
                    Node {
                        width: if wide { percent(32.4) } else { percent(100) },
                        height: px(if wide { 104 } else { 48 }),
                        padding: UiRect::axes(px(10), px(if wide { 9 } else { 0 })),
                        flex_direction: FlexDirection::Column,
                        justify_content: if wide { JustifyContent::FlexStart } else { JustifyContent::Center },
                        border: UiRect::all(px(1)),
                        border_radius: BorderRadius::all(px(8)),
                        overflow: Overflow::clip(),
                        ..default()
                    },
                    BorderColor::all(if worn { ORANGE } else if hot { PALE.with_alpha(0.55) } else { HAIR.with_alpha(0.07) }),
                    BackgroundColor(if worn { ORANGE.with_alpha(0.22) } else if hot && have { HOT } else { glass }),
                ))
                .with_children(|r| {
                    r.spawn((Node { width: percent(100), justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Center, ..default() }, Pickable::IGNORE)).with_children(|r| {
                        r.spawn((Node { flex_direction: FlexDirection::Column, ..default() }, Pickable::IGNORE)).with_children(|r| {
                            r.spawn((Text::new(name), text(if wide { 20.0 } else { 17.5 }, 600, if have { Color::WHITE } else { dim }), Pickable::IGNORE));
                            r.spawn((Text::new(stats(pick, gear_level)), text(13.0, 500, if have { pale } else { dim }), Pickable::IGNORE));
                        });
                        r.spawn((Node { flex_direction: FlexDirection::Column, align_items: AlignItems::FlexEnd, ..default() }, Pickable::IGNORE)).with_children(|r| {
                            let (tag, c) = if have { (if worn { "ON" } else { "" }.to_string(), Color::srgb(1.0, 0.72, 0.45)) } else { (format!("lv {need}"), dim) };
                            r.spawn((Text::new(tag), text(13.0, 700, c), Pickable::IGNORE));
                            // What it costs in combo flow.
                            let cost = if hinder > 0 { format!("-{hinder}%") } else { "0%".into() };
                            r.spawn((Text::new(cost), text(13.0, 600, if hinder > 0 { Color::srgb(1.0, 0.62, 0.42) } else { Color::srgb(0.45, 0.95, 0.62) }), Pickable::IGNORE));
                        });
                    });
                    if wide {
                        r.spawn((Text::new(describe(pick, gear_level).1), text(13.0, 500, if have { faint } else { dim }), Pickable::IGNORE));
                    }
                });
            };
            let shown = |s: Slot| s.items().into_iter().filter(|i| screen.wanted(*i, gear_level)).collect::<Vec<_>>();
            let title = |s: Slot| match s.key() {
                Some(a) => format!("{}   [{}]", s.title(), settings.binds.short(a)),
                None => s.title().to_string(),
            };
            let grid = Node { width: percent(100), height: px(570), column_gap: px(10), align_items: AlignItems::FlexStart, ..default() };
            if let Some(slot) = screen.only {
                root.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(6), ..grid }).with_children(|r| {
                    r.spawn((Text::new(title(slot)), text(15.0, 600, CYAN)));
                    r.spawn(Node { width: percent(100), flex_wrap: FlexWrap::Wrap, column_gap: percent(1.3), row_gap: px(8), align_content: AlignContent::FlexStart, ..default() }).with_children(|r| {
                        // Eighteen gloves do not fit with their texts.
                        let v = shown(slot);
                        let wide = v.len() <= 15;
                        for i in v {
                            if wide {
                                one(r, i, true);
                            } else {
                                r.spawn(Node { width: percent(32.4), ..default() }).with_children(|r| one(r, i, false));
                            }
                        }
                    });
                });
            } else {
                root.spawn(grid).with_children(|r| {
                    let gloves = shown(Slot::RightArm);
                    let half = gloves.len().min(9);
                    let columns = [
                        vec![(title(Slot::RightArm), gloves[..half].to_vec())],
                        vec![("GLOVES & TOOLS".to_string(), gloves[half..].to_vec())],
                        vec![(title(Slot::LeftArm), shown(Slot::LeftArm))],
                        vec![(title(Slot::Back), shown(Slot::Back))],
                        vec![(title(Slot::RightLeg), shown(Slot::RightLeg)), (title(Slot::LeftLeg), shown(Slot::LeftLeg))],
                    ];
                    for column in columns {
                        r.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(5), flex_grow: 1.0, flex_basis: px(0), ..default() }).with_children(|r| {
                            for (n, (title, items)) in column.into_iter().filter(|c| !c.1.is_empty()).enumerate() {
                                r.spawn((Text::new(title), text(15.0, 600, CYAN), Node { margin: UiRect::new(px(0), px(0), px(if n > 0 { 6 } else { 0 }), px(0)), ..default() }));
                                items.into_iter().for_each(|i| one(r, i, false));
                            }
                        });
                    }
                });
            }
            if Slot::ALL.iter().all(|s| shown(*s).is_empty()) {
                root.spawn((Text::new(format!("Nothing called \"{}\"", screen.query)), text(20.0, 600, pale), Node { position_type: PositionType::Absolute, left: px(28), top: px(200), ..default() }));
            }

            // Colourways and light.
            let swatch = |size: f32| Node {
                width: px(size),
                height: px(size),
                border: UiRect::all(px(2.5)),
                border_radius: BorderRadius::all(px(7)),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::FlexEnd,
                overflow: Overflow::clip(),
                ..default()
            };
            let edge = |pick: Pick, worn: bool| BorderColor::all(if worn { ORANGE } else if over == Some(pick) { Color::WHITE } else { Color::srgba(1.0, 1.0, 1.0, 0.15) });
            root.spawn(Node { width: percent(100), justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::FlexEnd, ..default() }).with_children(|r| {
                for (title, glove) in [("GLOVE COLOURWAY", true), ("GEAR COLOURWAY", false)] {
                    r.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(5), ..default() }).with_children(|r| {
                        r.spawn((Text::new(title), text(15.0, 600, CYAN)));
                        r.spawn(Node { column_gap: px(6), ..default() }).with_children(|r| {
                            for (i, s) in SKINS.iter().enumerate() {
                                let pick = if glove { Pick::GloveSkin(i) } else { Pick::LeftSkin(i) };
                                let worn = if glove { l.glove_skin } else { l.left_skin } as usize == i;
                                let have = p.has_skin(i);
                                let c = |v: [f32; 3]| Color::linear_rgb(v[0], v[1], v[2]).with_alpha(if have { 1.0 } else { 0.16 });
                                r.spawn((pick, Hovered(false), swatch(37.0), edge(pick, worn), BackgroundColor(c(s.base)))).with_children(|r| {
                                    r.spawn((Node { width: percent(100), height: px(9), ..default() }, BackgroundColor(c(s.trim)), Pickable::IGNORE));
                                    r.spawn((Node { width: percent(100), height: px(5), ..default() }, BackgroundColor(c(s.glow)), Pickable::IGNORE));
                                });
                            }
                        });
                    });
                }
            });
            root.spawn(Node { width: percent(100), justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::FlexEnd, ..default() }).with_children(|r| {
                r.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(5), ..default() }).with_children(|r| {
                    r.spawn((Text::new("ACCENT & LIGHT"), text(15.0, 600, CYAN)));
                    r.spawn(Node { column_gap: px(3), align_items: AlignItems::Center, ..default() }).with_children(|r| {
                        for i in 0..ACCENTS {
                            let c = crate::models::accent(i);
                            r.spawn((Pick::Accent(i), Hovered(false), Node { width: px(24), ..swatch(34.0) }, edge(Pick::Accent(i), l.accent == i), BackgroundColor(Color::linear_rgb(c[0], c[1], c[2]))));
                        }
                        for (pick, on, label) in [(Pick::Glowing, l.glowing, format!("Glow {}", if l.glowing { "On" } else { "Off" })), (Pick::Cycle, l.cycle > 0, format!("Cycle {}", ["Off", "Slow", "Fast", "Wild"][l.cycle as usize % 4]))] {
                            r.spawn((
                                pick,
                                Hovered(false),
                                Node { height: px(34), width: px(104), margin: UiRect::left(px(8)), align_items: AlignItems::Center, justify_content: JustifyContent::Center, border: UiRect::all(px(1)), border_radius: BorderRadius::MAX, ..default() },
                                edge(pick, on),
                                BackgroundColor(if on { ORANGE.with_alpha(0.35) } else { glass }),
                            ))
                            .with_child((Text::new(label), text(15.0, 600, PALE), Pickable::IGNORE));
                        }
                    });
                });
                r.spawn(Node { flex_direction: FlexDirection::Column, align_items: AlignItems::FlexEnd, ..default() }).with_children(|r| {
                    r.spawn((Text::new(format!("COMBO FLOW UP TO +{}%", l.flow(gear_level))), text(21.0, 600, ORANGE)));
                    r.spawn((Text::new(format!("+{FLOW}% with nothing on, over 50 s of combo")), text(14.0, 500, faint)));
                });
            });
        })
        .id();

    // --- beside the runner: whatever the pointer is on, or the glove that is worn ---
    let (name, info, c) = match screen.refused.filter(|r| over.is_none_or(|o| o == *r)) {
        Some(r) => {
            let (name, how) = describe(r, gear_level);
            let need = match r {
                Pick::GloveSkin(_) | Pick::LeftSkin(_) => how,
                r => format!("Unlocks at level {}.", card(r).2),
            };
            (format!("{name} is locked"), format!("{need} Turn on Sandbox above to use it right now."), ORANGE)
        }
        None => {
            let (name, info) = describe(over.filter(|o| !matches!(o, Pick::Only(_) | Pick::Clear)).unwrap_or(Pick::Glove(l.glove)), gear_level);
            (name, info, pale)
        }
    };
    let detail = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                right: px(28),
                bottom: px(24),
                width: percent(30.5),
                min_height: px(128),
                padding: UiRect::axes(px(24), px(16)),
                flex_direction: FlexDirection::Column,
                row_gap: px(6),
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(ROUND)),
                ..default()
            },
            rim(HAIR.alpha()),
            BackgroundColor(SLATE.with_alpha(0.82)),
            Pickable::IGNORE,
        ))
        .with_children(|r| {
            r.spawn((Text::new(name), text(23.0, 600, if c == ORANGE { ORANGE } else { PALE })));
            r.spawn((Text::new(info), text(17.0, 500, pale)));
        })
        .id();
    commands.entity(root).add_children(&[list, detail]);
}

/// Light on the runner while it is being dressed, whatever the hour.
#[derive(Component)]
pub struct ShowLight;

/// Put the runner on show while this is open.
pub fn stage(
    mut commands: Commands,
    menu: Res<Menu>,
    mut screen: ResMut<Screen>,
    args: Res<crate::args::Args>,
    state: Res<State<crate::session::Screen>>,
    mut player: ResMut<crate::player::Player>,
    lamp: Query<Entity, With<ShowLight>>,
    cam: Query<Entity, With<crate::player::MainCamera>>,
) {
    let open = menu.page == Page::Loadout && *state.get() == crate::session::Screen::Playing;
    if !open {
        if player.showroom.is_some() {
            player.showroom = None;
            lamp.iter().for_each(|e| commands.entity(e).despawn());
        }
        return;
    }
    let slot = screen.showing();
    if let Some(s) = &mut player.showroom {
        if s.slot != slot {
            s.slot = slot;
        }
    } else {
        player.showroom = Some(crate::player::Stage::new(slot));
        // For pictures of one slot.
        match args.ui.as_deref() {
            Some("loadoutback") => screen.only = Some(Slot::Back),
            Some("loadoutarm") => screen.only = Some(Slot::LeftArm),
            _ => {}
        }
        if let Ok(cam) = cam.single() {
            commands.entity(cam).with_child((ShowLight, PointLight { intensity: 260_000.0, range: 14.0, color: Color::srgb(1.0, 0.96, 0.90), ..default() }, Transform::from_xyz(2.6, 1.6, 0.2)));
        }
    }
}

/// Letters go to the search, wherever the pointer is.
pub fn typing(menu: Res<Menu>, settings: Res<Settings>, mut keys: MessageReader<KeyboardInput>, mut screen: ResMut<Screen>) {
    if menu.page != Page::Loadout {
        keys.clear();
        if !screen.query.is_empty() || screen.only.is_some() {
            (screen.query, screen.only) = (String::new(), None);
        }
        return;
    }
    for k in keys.read().filter(|k| k.state.is_pressed()) {
        // The key that closes this is not a letter here.
        if settings.binds.get(Action::Loadout).contains(&crate::binds::Bind::Key(k.key_code)) {
            continue;
        }
        match &k.logical_key {
            Key::Character(c) if screen.query.chars().count() < 18 => {
                screen.query.extend(c.chars().filter(|c| c.is_alphanumeric() || *c == '+'));
            }
            Key::Space if !screen.query.is_empty() && screen.query.len() < 18 => screen.query.push(' '),
            Key::Backspace if !screen.query.is_empty() => drop(screen.query.pop()),
            _ => {}
        }
    }
}

pub fn input(
    mut commands: Commands,
    menu: Res<Menu>,
    mut screen: ResMut<Screen>,
    mut profile: ResMut<Profile>,
    picks: Query<(&Pick, &Hovered)>,
    mouse: Res<ButtonInput<MouseButton>>,
    sounds: Res<Sounds>,
    settings: Res<Settings>,
) {
    if menu.page != Page::Loadout {
        if screen.over.is_some() || screen.refused.is_some() {
            (screen.over, screen.refused) = (None, None);
        }
        return;
    }
    let over = picks.iter().find(|(_, h)| h.0).map(|(p, _)| *p);
    if screen.over != over {
        screen.over = over;
    }
    let Some(pick) = over.filter(|_| mouse.just_pressed(MouseButton::Left)) else { return };
    match pick {
        Pick::Only(s) => screen.only = s,
        Pick::Clear => screen.query.clear(),
        _ => {}
    }
    if matches!(pick, Pick::Only(_) | Pick::Clear) {
        play(&mut commands, &sounds, Sfx::Tick, settings.audio.master * settings.audio.sfx, 1.0);
        return;
    }
    let p = &mut profile.data;
    let mut l = p.loadout;
    let ok = match pick {
        Pick::Glove(g) if p.has(g) => {
            l.glove = g;
            true
        }
        Pick::Left(g) if p.has(g) => {
            l.left = g;
            true
        }
        Pick::Back(g) if p.has(g) => {
            l.back = g;
            true
        }
        Pick::Leg(g) if p.has(g) => {
            l.leg = g;
            true
        }
        Pick::Hip(g) if p.has(g) => {
            l.hip = g;
            true
        }
        Pick::Accent(i) => {
            l.accent = i;
            true
        }
        Pick::Glowing => {
            l.glowing = !l.glowing;
            true
        }
        Pick::Cycle => {
            l.cycle = (l.cycle + 1) % CYCLES;
            true
        }
        Pick::GloveSkin(i) if p.has_skin(i) => {
            l.glove_skin = i as u8;
            true
        }
        Pick::LeftSkin(i) if p.has_skin(i) => {
            l.left_skin = i as u8;
            true
        }
        Pick::Sandbox => {
            p.sandbox = !p.sandbox;
            true
        }
        _ => false,
    };
    p.loadout = l;
    p.repair();
    profile.touch();
    screen.refused = (!ok).then_some(pick);
    // What was put on answers with a sound of its own.
    if !ok {
        play(&mut commands, &sounds, Sfx::Miss, settings.audio.master * settings.audio.sfx, 1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness::Game;
    use crate::viewmodel::Dressing;

    fn worn(g: &Game) -> Loadout {
        g.app.world().resource::<Profile>().data.loadout
    }

    /// What the first-person arms are made of right now.
    fn hands(g: &mut Game) -> Vec<Entity> {
        let mut v: Vec<_> = g.app.world_mut().query_filtered::<Entity, With<Dressing>>().iter(g.app.world()).collect();
        v.sort();
        v
    }

    #[test]
    fn tab_opens_and_closes_it_and_the_pointer_follows() {
        let mut g = Game::playing();
        assert!(g.page() == Page::Closed && !g.pointer_free());
        for (open, close) in [(KeyCode::Tab, KeyCode::Tab), (KeyCode::Tab, KeyCode::Escape)] {
            // Even in the middle of a run, with keys held down.
            g.press(KeyCode::KeyW);
            g.frames(10);
            g.tap(open);
            assert!(g.page() == Page::Loadout && g.pointer_free(), "did not open");
            let middle = g.pointer_at().expect("the pointer is not in the window");
            assert!(middle.distance(Vec2::new(800.0, 450.0)) < 2.0, "the pointer appeared at {middle}");
            g.frames(2);
            assert!(g.sees("GEAR & GLOVES"));
            // The view holds still while the mouse moves over the menu.
            let yaw = g.player().yaw;
            g.look(Vec2::new(300.0, 80.0));
            assert_eq!(g.player().yaw, yaw, "the camera moved behind the menu");
            g.tap(close);
            assert!(g.page() == Page::Closed && !g.pointer_free(), "did not close");
            g.frames(2);
            assert!(!g.sees("GEAR & GLOVES"));
            g.look(Vec2::new(300.0, 0.0));
            assert_ne!(g.player().yaw, yaw, "the camera is still locked");
            g.release(KeyCode::KeyW);
        }
        // And from any key it is moved to.
        g.app.world_mut().resource_mut::<Settings>().binds.set(Action::Loadout, 0, crate::binds::Bind::Key(KeyCode::KeyL));
        g.tap(KeyCode::Tab);
        assert_eq!(g.page(), Page::Closed);
        g.tap(KeyCode::KeyL);
        assert_eq!(g.page(), Page::Loadout);
        g.tap(KeyCode::KeyL);
        assert_eq!(g.page(), Page::Closed);
    }

    #[test]
    fn the_pause_menu_leads_there_too() {
        let mut g = Game::playing();
        g.tap(KeyCode::Escape);
        // Right under Resume, above the settings.
        let y = |g: &mut Game, t: &str| g.find(t).center().y;
        let (resume, gear, keys, settings) = (y(&mut g, "Resume"), y(&mut g, "Gear & Gloves"), y(&mut g, "Keybinds"), y(&mut g, "Settings"));
        assert!(resume < gear && gear < keys && keys < settings);
        g.click("Gear & Gloves");
        assert!(g.page() == Page::Loadout && g.sees("Sandbox: Unlock All Gear"));
        g.tap(KeyCode::Escape);
        assert!(g.page() == Page::Closed && !g.pointer_free());
        // Its key works from the pause menu as well.
        g.tap(KeyCode::Escape);
        g.tap(KeyCode::Tab);
        assert_eq!(g.page(), Page::Loadout);
    }

    #[test]
    fn every_item_is_shown_and_equips_with_a_click() {
        let mut g = Game::playing();
        g.tap(KeyCode::Tab);
        g.frames(2);
        for t in ["RIGHT ARM", "GLOVES & TOOLS", "LEFT ARM   [E]", "BACK   [R]", "RIGHT LEG   [V]", "LEFT LEG   [X]", "GLOVE COLOURWAY", "GEAR COLOURWAY", "ACCENT & LIGHT", "COMBO FLOW UP TO +295%"] {
            assert!(g.sees(t), "{t}");
        }
        // Every card names its item, its powers and what it costs in flow.
        for t in ["WCP 12  WRP 80", "WCP 14  WRP 85", "WCP 16  WRP 90", "WCP 18  WRP 94", "WCP 20  WRP 99", "WCP 21  WRP 101", "WCP 22  WRP 103", "WCP 23  WRP 104", "WCP 24  WRP 105", "WCP 25  WRP 106", "WCP 26  WRP 107", "-75%", "-60%", "-100%", "-5%"] {
            assert!(g.sees(t), "{t}");
        }
        // A beginner's click on something locked says why, and what to do.
        g.click("Radiant Glove");
        assert_eq!(worn(&g).glove, Glove::Runner);
        assert!(g.sees("Radiant Glove is locked") && g.sees("Unlocks at level 42. Turn on Sandbox above"));
        assert!(g.sees("Unlock All Gear   OFF"));
        g.click("Sandbox: Unlock All Gear");
        assert!(g.sees("Unlock All Gear   ON"));

        // Every single item, by clicking its name: worn at once, by the controller
        // as well, and the hands are remade each time it changes what they show.
        let mut last = hands(&mut g);
        assert!(!last.is_empty());
        for glove in Glove::ALL.iter().rev() {
            g.click(glove.name());
            assert_eq!((worn(&g).glove, g.player().sim.loadout.glove), (*glove, *glove));
            let now = hands(&mut g);
            assert!(now != last, "the hands still wear the old gloves");
            last = now;
        }
        for left in LeftGear::ALL.iter().rev() {
            g.click(left.name());
            assert_eq!((worn(&g).left, g.player().sim.loadout.left), (*left, *left));
            let now = hands(&mut g);
            assert!(now != last, "the left arm did not change");
            last = now;
        }
        // Three columns have a "Nothing" in them, so these are found by what they are.
        let click = |g: &mut Game, want: Pick| {
            let e = g.app.world_mut().query::<(Entity, &Pick)>().iter(g.app.world()).find(|p| *p.1 == want).unwrap().0;
            let at = g.place(e).unwrap().center();
            g.click_at(at, MouseButton::Left);
        };
        for back in BackGear::ALL.iter().rev() {
            click(&mut g, Pick::Back(*back));
            assert_eq!((worn(&g).back, g.player().sim.loadout.back), (*back, *back));
        }
        for leg in LegGear::ALL.iter().rev() {
            click(&mut g, Pick::Leg(*leg));
            assert_eq!((worn(&g).leg, g.player().sim.loadout.leg), (*leg, *leg));
        }
        for hip in HipGear::ALL.iter().rev() {
            click(&mut g, Pick::Hip(*hip));
            assert_eq!((worn(&g).hip, g.player().sim.loadout.hip), (*hip, *hip));
        }
        click(&mut g, Pick::Accent(9));
        click(&mut g, Pick::Glowing);
        click(&mut g, Pick::Cycle);
        assert_eq!((worn(&g).accent, worn(&g).glowing, worn(&g).cycle), (9, true, 1));
        // Colourways, both arms, all of them.
        let picks: Vec<(Entity, Pick)> = g.app.world_mut().query::<(Entity, &Pick)>().iter(g.app.world()).map(|(e, p)| (e, *p)).collect();
        assert_eq!(picks.iter().filter(|p| matches!(p.1, Pick::GloveSkin(_) | Pick::LeftSkin(_))).count(), 2 * SKINS.len());
        for i in 0..SKINS.len() {
            for want in [Pick::GloveSkin(i), Pick::LeftSkin(i)] {
                let e = g.app.world_mut().query::<(Entity, &Pick)>().iter(g.app.world()).find(|p| *p.1 == want).unwrap().0;
                let at = g.place(e).unwrap().center();
                g.click_at(at, MouseButton::Left);
            }
            assert_eq!((worn(&g).glove_skin as usize, worn(&g).left_skin as usize), (i, i));
        }
        // Without the sandbox, only what has been earned stays on.
        g.click("Sandbox: Unlock All Gear");
        assert_eq!(worn(&g), Loadout { glove: Glove::Bare, accent: 9, glowing: true, cycle: 1, ..default() });
    }

    #[test]
    fn everything_fits_beside_the_runner() {
        for size in [UVec2::new(1280, 720), UVec2::new(1600, 900), UVec2::new(3440, 1440)] {
            for only in std::iter::once(None).chain(Slot::ALL.into_iter().map(Some)) {
                let mut g = Game::sized(size);
                {
                    let mut p = g.app.world_mut().resource_mut::<Profile>();
                    p.data.sandbox = true;
                    p.data.loadout = Loadout { glove: Glove::Adaptive, left: LeftGear::Grappler, back: BackGear::Overdrive, leg: LegGear::Impact, hip: HipGear::Can, ..default() };
                }
                g.tap(KeyCode::Tab);
                g.app.world_mut().resource_mut::<Screen>().only = only;
                g.frames(3);
                let lines: Vec<(String, Rect)> = g.texts().into_iter().map(|t| (t.1, t.2)).collect();
                assert!(lines.len() > if only.is_none() { 120 } else { 20 });
                if only.is_none() {
                    // Longest numbers next to the tag that says it is on: one line each.
                    for t in ["14.5 to 24.0 m, once", "15 s in, wait 5-26 s", "Full health, or a hop", "75 m/s or no limit"] {
                        let r = lines.iter().find(|l| l.0 == t).unwrap_or_else(|| panic!("no \"{t}\"")).1;
                        assert!(r.height() < 22.0 * size.y as f32 / 1080.0, "\"{t}\" wraps at {size}: {r:?}");
                    }
                }
                // Nothing runs out of its card at the bottom.
                let cards: Vec<Entity> = g.app.world_mut().query::<(Entity, &Pick)>().iter(g.app.world()).filter(|p| !card(*p.1).0.is_empty()).map(|p| p.0).collect();
                for r in cards.into_iter().map(|e| g.place(e).unwrap()) {
                    for (t, q) in lines.iter().filter(|l| r.contains(Vec2::new(l.1.center().x, l.1.min.y + 1.0))) {
                        assert!(q.max.y <= r.max.y + 1.0, "\"{t}\" is cut off at {size}, {only:?}: {q:?} in {r:?}");
                    }
                }
                let (w, h) = (size.x as f32, size.y as f32);
                for (i, (t, r)) in lines.iter().enumerate() {
                    assert!(r.min.x > 0.0 && r.max.x < w && r.min.y > 0.0 && r.max.y < h, "\"{t}\" at {size}, {only:?}: {r:?}");
                    // Between the pane and the card below, the runner has the view alone.
                    assert!(r.max.x < w * 0.68 || r.min.y > h * 0.70, "\"{t}\" stands in front of the runner at {size}: {r:?}");
                    for (u, q) in &lines[i + 1..] {
                        let o = r.intersect(*q).size();
                        assert!(o.x <= 1.0 || o.y <= 3.0, "\"{t}\" covers \"{u}\" at {size}, {only:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn search_and_filters_find_things() {
        let mut g = Game::playing();
        g.tap(KeyCode::Tab);
        g.frames(2);
        let find = |g: &mut Game, q: &str| {
            g.app.world_mut().resource_mut::<Screen>().query = q.into();
            g.frames(2);
            let mut v: Vec<&'static str> = g.app.world_mut().query::<&Pick>().iter(g.app.world()).map(|p| card(*p).0).filter(|n| !n.is_empty()).collect();
            v.sort();
            v
        };
        assert_eq!(find(&mut g, "").len(), Glove::ALL.len() + LeftGear::ALL.len() + BackGear::ALL.len() + LegGear::ALL.len() + HipGear::ALL.len());
        // By name, by what it says, by its numbers, by several words.
        assert_eq!(find(&mut g, "clamp"), ["Clamp Gauntlet"]);
        assert!(find(&mut g, "wallrun +50").contains(&"Mag Rail"));
        assert_eq!(find(&mut g, "cyber leg"), ["Cyber Leg"]);
        assert!(find(&mut g, "zzz").is_empty() && g.sees("Nothing called \"zzz\""));
        // One slot alone, with its texts; and back.
        find(&mut g, "");
        g.click("Back");
        g.frames(2);
        assert!(g.sees("Phase Sword") && !g.sees("Radiant Glove") && g.sees(BackGear::Sword.text()));
        g.click("All");
        g.frames(2);
        assert!(g.sees("Radiant Glove"));
        // Typing goes there, and closing forgets it.
        g.type_text("ice");
        g.frames(2);
        assert!(g.sees("ice_") && g.sees("Ice Axe") && !g.sees("Radiant Glove"));
        g.tap(KeyCode::Tab);
        g.tap(KeyCode::Tab);
        g.frames(2);
        assert!(g.sees("Type to search") && g.sees("Radiant Glove"));
    }
}
