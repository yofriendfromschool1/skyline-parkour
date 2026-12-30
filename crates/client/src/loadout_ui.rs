//! Gear & Gloves: five slots with search and filters on a pane of glass, and beside it
//! the runner, turning to show every change as it is made.

use crate::audio::{Sfx, Sounds, play};
use crate::binds::Action;
use crate::hud::text;
use crate::icons::{Icon, Icons};
use crate::ui::{CLEAR, CYAN, DIM, FAINT, GLASS, GREEN, Glide, HAIR, HOT, Leaf, ONE_LINE, ORANGE, PALE, RED, ROUND, SNUG, groove, key_cap, micro, switch};
use crate::menu::{Menu, Page};
use crate::player::Focus;
use crate::profile::Profile;
use crate::settings::Settings;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::text::LetterSpacing;
use shared::GameMode;
use shared::loadout::{ACCENTS, BackGear, CYCLES, FLOW, Glove, HipGear, Item, LeftGear, LegGear, Loadout, Need, RebornCable, RebornGear, RebornGlove, RebornPrimary, SKINS};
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
    /// Pure Reborn Beta kit & runner style picks (ZERO Legacy items).
    RebornGlove(RebornGlove),
    RebornPrimary(RebornPrimary),
    RebornTier(RebornPrimary, u8),
    RebornCable(RebornCable),
    Reborn(RebornGear),
    RebornSkin(usize),
    RebornAccent(u8),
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

    fn icon(self) -> crate::icons::Icon {
        crate::hud::SLOTS[Self::ALL.iter().position(|s| *s == self).unwrap_or(0)]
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
            Self::Glove(_) | Self::GloveSkin(_) | Self::Accent(_) | Self::Glowing | Self::Cycle | Self::RebornGlove(_) => Slot::RightArm,
            Self::Left(_) | Self::LeftSkin(_) | Self::RebornPrimary(_) | Self::RebornTier(..) => Slot::LeftArm,
            Self::Back(_) | Self::RebornCable(_) => Slot::Back,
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
            let (name, info) = describe(p);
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
            BackGear::RocketLauncher => "Sandbox · Rocket Jump".into(),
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
fn describe(p: Pick) -> (String, String) {
    let about = |text: &str| (card(p).0.to_string(), text.to_string());
    match p {
        Pick::Glove(g) => {
            (g.name().into(), g.text().into())
        }
        Pick::Left(g) => about(g.text()),
        Pick::Back(g) => about(g.text()),
        Pick::Leg(g) => about(g.text()),
        Pick::Hip(g) => about(g.text()),
        Pick::GloveSkin(i) | Pick::LeftSkin(i) => {
            let s = &SKINS[i];
            let need = s.needs.map_or("Yours from the start.".to_string(), Need::text);
            (s.name.into(), need)
        }
        Pick::Only(_) | Pick::Clear => default(),
        Pick::Accent(_) => ("Accent colour".into(), "Colours the Pro Custom Glove, and the light of any glove that glows.".into()),
        Pick::Glowing => ("Glowing glove".into(), "The whole glove gives off the accent colour.".into()),
        Pick::Cycle => ("Colour cycle".into(), "Runs the light through all colours, on the Twin Star Glove and everything above it.".into()),
        Pick::Sandbox => ("Sandbox".into(), "Opens every item to try. Your earned level and unlocks stay as they are.".into()),
        Pick::RebornGlove(g) => (g.name().into(), g.text().into()),
        Pick::RebornPrimary(pr) => (pr.name().into(), pr.text().into()),
        Pick::RebornTier(pr, t) => (format!("{} Tier {t}", pr.name()), format!("Unlocks at level {}.", RebornPrimary::tier_level(t))),
        Pick::RebornCable(c) => (c.name().into(), c.text().into()),
        Pick::Reborn(g) => (g.title().into(), g.text().into()),
        Pick::RebornSkin(i) => (SKINS[i % SKINS.len()].name.into(), "Reborn runner appearance.".into()),
        Pick::RebornAccent(_) => ("Visor & Trim Accent".into(), "Colors your Reborn runner trim and accents.".into()),
    }
}

/// What can be compared between two things for the same place, in numbers the controller
/// really uses: name, value, the most there is, unit, digits.
fn measures(p: Pick, now: Loadout, level: u32) -> Vec<(&'static str, f32, f32, &'static str, usize)> {
    let with = match p {
        Pick::Glove(glove) => Loadout { glove, ..now },
        Pick::Left(left) => Loadout { left, ..now },
        Pick::Back(back) => Loadout { back, ..now },
        Pick::Leg(leg) => Loadout { leg, ..now },
        Pick::Hip(hip) => Loadout { hip, ..now },
        _ => return vec![],
    };
    let (tune, k) = (Tuning::default(), with.perks(level));
    let flow = ("COMBO FLOW", with.flow(level) as f32, FLOW as f32, "%", 0);
    match p {
        Pick::Glove(_) => vec![("CLIMB BOOST", boost_height(&tune, tune.wcb_min, 1.2, k.climb), 17.0, " m", 1), ("WALLRUN", tune.wallrun_time * k.wallrun, 4.2, " s", 2), flow],
        Pick::Leg(_) => vec![("SAFE FALL", k.landing, 12.0, " m more", 0), flow],
        Pick::Left(_) => vec![("WALLRUN", tune.wallrun_time * k.wallrun, 4.2, " s", 2), flow],
        _ => vec![flow],
    }
}

/// Everything the page is drawn from.
struct Sheet<'a> {
    screen: &'a Screen,
    p: &'a shared::progress::Progress,
    icons: &'a Icons,
    level: u32,
}

impl Sheet<'_> {
    fn has(&self, pick: Pick) -> (bool, bool) {
        let (p, l) = (self.p, &self.p.loadout);
        match pick {
            Pick::Glove(g) => (p.has(g), l.glove == g),
            Pick::Left(g) => (p.has(g), l.left == g),
            Pick::Back(g) => (p.has(g), l.back == g),
            Pick::Leg(g) => (p.has(g), l.leg == g),
            Pick::Hip(g) => (p.has(g), l.hip == g),
            _ => (true, false),
        }
    }

    /// One thing to wear.
    fn card(&self, r: &mut ChildSpawnerCommands, pick: Pick, wide: bool) {
        let (have, worn) = self.has(pick);
        let (name, hinder, need) = card(pick);
        let quiet = FAINT.mix(&Color::BLACK, 0.28);
        let (back, edge) = ground(worn);
        r.spawn((
            pick,
            Hovered(false),
            Worn(worn),
            Node {
                width: if wide { percent(32.5) } else { percent(100) },
                height: px(if wide { 118 } else { 46 }),
                padding: UiRect::axes(px(12), px(if wide { 12 } else { 0 })),
                flex_direction: FlexDirection::Column,
                row_gap: px(5),
                justify_content: if wide { JustifyContent::FlexStart } else { JustifyContent::Center },
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(SNUG)),
                overflow: Overflow::clip(),
                ..default()
            },
            Glide::at(back, edge),
        ))
        .with_children(|r| {
            r.spawn((Node { width: percent(100), justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Center, column_gap: px(6), ..default() }, Pickable::IGNORE)).with_children(|r| {
                r.spawn((Node { flex_direction: FlexDirection::Column, ..default() }, Pickable::IGNORE)).with_children(|r| {
                    r.spawn((Text::new(name), ONE_LINE, text(if wide { 20.5 } else { 17.5 }, 600, if have { PALE } else { quiet }), Pickable::IGNORE));
                    r.spawn((Text::new(stats(pick, self.level)), ONE_LINE, text(13.5, 500, if have { FAINT } else { quiet }), Pickable::IGNORE));
                });
                r.spawn((Node { flex_direction: FlexDirection::Column, align_items: AlignItems::FlexEnd, row_gap: px(2), ..default() }, Pickable::IGNORE)).with_children(|r| {
                    // On, or what opens it, over what it costs in combo flow.
                    if worn {
                        r.spawn(self.icons.at(Icon::Tick, 14.0, ORANGE));
                    } else if !have {
                        r.spawn((Node { column_gap: px(4), align_items: AlignItems::Center, ..default() }, Pickable::IGNORE)).with_children(|r| {
                            r.spawn(self.icons.at(Icon::Lock, 11.0, quiet));
                            r.spawn((Text::new(format!("{need}")), ONE_LINE, text(13.0, 600, quiet), Pickable::IGNORE));
                        });
                    }
                    let cost = if hinder > 0 { format!("-{hinder}%") } else { "0%".into() };
                    r.spawn((Text::new(cost), ONE_LINE, text(13.0, 600, if !have { quiet } else if hinder > 0 { Color::srgb(1.0, 0.68, 0.48) } else { GREEN }), Pickable::IGNORE));
                });
            });
            if wide {
                r.spawn((Text::new(describe(pick).1), text(14.0, 400, if have { DIM } else { quiet }), Pickable::IGNORE));
            }
        });
    }

    fn shown(&self, s: Slot) -> Vec<Pick> {
        s.items().into_iter().filter(|i| self.screen.wanted(*i, self.level)).collect()
    }
}

/// Whether a card is what the runner wears.
#[derive(Component)]
pub struct Worn(bool);

fn ground(worn: bool) -> (Color, Color) {
    if worn { (ORANGE.with_alpha(0.20), ORANGE) } else { (GLASS, HAIR.with_alpha(0.07)) }
}

/// The card under the pointer lights up; nothing is built again for that.
pub fn hover(mut q: Query<(&Pick, &Hovered, Option<&Worn>, &mut Glide)>) {
    for (pick, h, worn, mut to) in &mut q {
        let Some(worn) = worn else { continue };
        let (back, edge) = ground(worn.0);
        let want = match (h.0, worn.0) {
            (true, false) => Glide { back: HOT, edge: PALE.with_alpha(0.50) },
            (true, true) => Glide { back: ORANGE.with_alpha(0.30), edge },
            _ => Glide { back, edge },
        };
        let _ = pick;
        to.set_if_neq(want);
    }
}

/// The title of a part of the page, with the icon and the key of its slot.
fn heading(r: &mut ChildSpawnerCommands, icons: &Icons, slot: Option<Slot>, title: &str, key: Option<&str>) {
    r.spawn((Node { height: px(24), column_gap: px(8), align_items: AlignItems::Center, ..default() }, Pickable::IGNORE)).with_children(|r| {
        if let Some(s) = slot {
            r.spawn(icons.at(s.icon(), 17.0, CYAN));
        }
        r.spawn((Text::new(title), micro(13.0, CYAN)));
        if let Some(k) = key {
            key_cap(r, k, 11.5, DIM);
        }
    });
}

#[allow(clippy::too_many_arguments)]
pub fn build(
    mut commands: Commands,
    menu: Res<Menu>,
    profile: Res<Profile>,
    (settings, icons, city): (Res<Settings>, Res<Icons>, Res<crate::city_view::CityRes>),
    mut screen: ResMut<Screen>,
    old: Query<Entity, With<Root>>,
    notes: Query<Entity, With<Detail>>,
    (mut told, mut listed, mut last_mode): (Local<[Option<Pick>; 2]>, Local<(Option<Slot>, String)>, Local<Option<GameMode>>),
) {
    let open = menu.page == Page::Loadout;
    let mode = city.city.mode;
    let mode_changed = *last_mode != Some(mode);
    *last_mode = Some(mode);
    let over = screen.over.filter(|o| !matches!(o, Pick::Only(_) | Pick::Clear));
    let moved = std::mem::replace(&mut *told, [over, screen.refused]) != [over, screen.refused];
    let other = listed.0 != screen.only || listed.1 != screen.query || mode_changed;
    let level = profile.data.gear_level();
    if screen.built == open && !(open && (profile.is_changed() || other)) {
        // Only the pointer moved: only what is written about it changes.
        if open && mode == GameMode::Legacy && moved && let Ok(root) = old.single() {
            notes.iter().for_each(|e| commands.entity(e).try_despawn());
            commands.entity(root).with_children(|r| detail(r, &screen, &profile.data, level));
        }
        return;
    }
    screen.built = open;
    *listed = (screen.only, screen.query.clone());
    for e in &old {
        commands.entity(e).try_despawn();
    }
    if !open {
        return;
    }
    if mode == GameMode::Reborn {
        build_reborn(&mut commands, &profile.data, &icons);
        return;
    }
    let p = &profile.data;
    let l = p.loadout;
    let (own, k) = level_of(p.xp);
    let on = p.sandbox;
    let sheet = Sheet { screen: &screen, p, icons: &icons, level };
    commands.spawn((Root, Leaf(Vec2::new(-26.0, 0.0)), GlobalZIndex(10), Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() }, Pickable::IGNORE)).with_children(|root| {
        // --- the pane with everything there is to wear ---
        root.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(28),
                top: px(26),
                bottom: px(26),
                width: percent(65),
                padding: UiRect::axes(px(30), px(24)),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                border_radius: BorderRadius::all(px(ROUND + 4.0)),
                ..default()
            },
            MaterialNode(crate::glass::PAGE),
        ))
        .with_children(|root| {
            root.spawn(Node { width: percent(100), justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::FlexEnd, ..default() }).with_children(|r| {
                r.spawn(Node { flex_direction: FlexDirection::Column, ..default() }).with_children(|r| {
                    r.spawn(Node { column_gap: px(12), align_items: AlignItems::Center, ..default() }).with_children(|r| {
                        r.spawn((Node { width: px(34), height: px(3), border_radius: BorderRadius::MAX, ..default() }, BackgroundColor(ORANGE)));
                        r.spawn((Text::new("WHAT YOU WEAR"), micro(13.0, ORANGE.mix(&Color::WHITE, 0.18))));
                    });
                    r.spawn((Text::new("GEAR & GLOVES"), ONE_LINE, text(44.0, 700, PALE), LetterSpacing::Px(1.0)));
                });
                r.spawn(Node { flex_direction: FlexDirection::Column, align_items: AlignItems::FlexEnd, row_gap: px(7), margin: UiRect::bottom(px(5)), ..default() }).with_children(|r| {
                    r.spawn(Node { column_gap: px(14), align_items: AlignItems::Baseline, ..default() }).with_children(|r| {
                        r.spawn((Text::new(&settings.player.name), ONE_LINE, text(18.0, 500, DIM)));
                        r.spawn((Text::new(format!("Level {own}")), ONE_LINE, text(23.0, 700, PALE)));
                    });
                    let (node, back) = groove(5.0);
                    r.spawn((Node { width: px(340), ..node }, back)).with_child((Node { width: percent(k * 100.0), height: percent(100), border_radius: BorderRadius::MAX, ..default() }, BackgroundColor(ORANGE)));
                    r.spawn((Text::new(format!("{} XP    bags {} common  {} rare  {} epic", p.xp, p.common, p.rare, p.epic)), ONE_LINE, text(15.0, 500, FAINT)));
                });
            });

            // Search, one tab for each slot, and the sandbox switch.
            root.spawn(Node { width: percent(100), column_gap: px(12), align_items: AlignItems::Center, ..default() }).with_children(|r| {
                let typed = !screen.query.is_empty();
                r.spawn((
                    Node { width: px(214), height: px(44), padding: UiRect::horizontal(px(14)), column_gap: px(10), align_items: AlignItems::Center, border: UiRect::all(px(1)), border_radius: BorderRadius::all(px(SNUG)), ..default() },
                    BorderColor::all(if typed { CYAN.with_alpha(0.75) } else { HAIR.with_alpha(0.14) }),
                    BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.32)),
                ))
                .with_children(|r| {
                    r.spawn(icons.at(Icon::Lens, 16.0, if typed { CYAN } else { FAINT }));
                    r.spawn((Text::new(if typed { format!("{}_", screen.query) } else { "Type to search".into() }), ONE_LINE, text(17.0, 500, if typed { PALE } else { FAINT }), Pickable::IGNORE));
                    if typed {
                        r.spawn((Pick::Clear, Hovered(false), Node { width: px(24), height: px(24), margin: UiRect::left(auto()), align_items: AlignItems::Center, justify_content: JustifyContent::Center, border_radius: BorderRadius::MAX, ..default() }, BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.16))))
                            .with_child((Text::new("x"), text(15.0, 600, PALE), Pickable::IGNORE));
                    }
                });
                r.spawn((Node { padding: UiRect::all(px(4)), column_gap: px(3), border: UiRect::all(px(1)), border_radius: BorderRadius::all(px(ROUND - 2.0)), ..default() }, BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.32)), BorderColor::all(HAIR.with_alpha(0.10)))).with_children(|r| {
                    for (only, label) in std::iter::once((None, "All")).chain(Slot::ALL.into_iter().zip(["Arm R", "Arm L", "Back", "Leg R", "Leg L"]).map(|(s, l)| (Some(s), l))) {
                        let picked = screen.only == only;
                        let (back, edge) = if picked { (ORANGE.with_alpha(0.92), Color::srgb(1.0, 0.62, 0.36)) } else { (CLEAR, CLEAR) };
                        r.spawn((Pick::Only(only), Hovered(false), Node { height: px(34), padding: UiRect::horizontal(px(12)), column_gap: px(8), align_items: AlignItems::Center, border: UiRect::all(px(1)), border_radius: BorderRadius::all(px(SNUG - 1.0)), ..default() }, Glide::at(back, edge)))
                            .with_children(|r| {
                                if let Some(s) = only {
                                    r.spawn(icons.at(s.icon(), 16.0, if picked { Color::WHITE } else { DIM }));
                                }
                                r.spawn((Text::new(label), ONE_LINE, text(16.5, 600, if picked { Color::WHITE } else { DIM }), Pickable::IGNORE));
                            });
                    }
                });
                r.spawn(Node { flex_grow: 1.0, ..default() });
                r.spawn((Pick::Sandbox, Hovered(false), Node { height: px(44), padding: UiRect::new(px(4), px(0), px(0), px(0)), column_gap: px(12), align_items: AlignItems::Center, ..default() }, BackgroundColor(CLEAR))).with_children(|r| {
                    r.spawn((Text::new(format!("Sandbox: Unlock All Gear   {}", if on { "ON" } else { "OFF" })), ONE_LINE, text(16.0, 600, if on { PALE } else { DIM }), Pickable::IGNORE));
                    switch(r, on);
                });
            });

            // The cards: every slot side by side, or one of them with more to read.
            let key = |s: Slot| s.key().map(|a| settings.binds.short(a));
            let grid = Node { width: percent(100), height: px(566), column_gap: px(12), align_items: AlignItems::FlexStart, ..default() };
            if let Some(slot) = screen.only {
                root.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(9), ..grid }).with_children(|r| {
                    heading(r, &icons, Some(slot), slot.title(), key(slot));
                    r.spawn(Node { width: percent(100), flex_wrap: FlexWrap::Wrap, column_gap: percent(1.25), row_gap: px(10), align_content: AlignContent::FlexStart, ..default() }).with_children(|r| {
                        // Eighteen gloves do not fit with their texts.
                        let v = sheet.shown(slot);
                        let wide = v.len() <= 12;
                        for i in v {
                            if wide {
                                sheet.card(r, i, true);
                            } else {
                                r.spawn(Node { width: percent(32.5), ..default() }).with_children(|r| sheet.card(r, i, false));
                            }
                        }
                    });
                });
            } else {
                root.spawn(grid).with_children(|r| {
                    let gloves = sheet.shown(Slot::RightArm);
                    let half = gloves.len().min(9);
                    let columns = [
                        vec![(Some(Slot::RightArm), gloves[..half].to_vec())],
                        vec![(None, gloves[half..].to_vec())],
                        vec![(Some(Slot::LeftArm), sheet.shown(Slot::LeftArm))],
                        vec![(Some(Slot::Back), sheet.shown(Slot::Back))],
                        vec![(Some(Slot::RightLeg), sheet.shown(Slot::RightLeg)), (Some(Slot::LeftLeg), sheet.shown(Slot::LeftLeg))],
                    ];
                    // Ten things for the back are the most in one column.
                    for column in columns {
                        r.spawn(Node { flex_direction: FlexDirection::Column, flex_grow: 1.0, flex_basis: px(0), ..default() }).with_children(|r| {
                            for (n, (slot, items)) in column.into_iter().filter(|c| !c.1.is_empty()).enumerate() {
                                r.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(if items.len() > 10 { 2.5 } else if items.len() > 9 { 3.2 } else { 7.0 }), margin: UiRect::top(px(if n > 0 { 6 } else { 0 })), ..default() }).with_children(|r| {
                                    heading(r, &icons, slot, slot.map_or("GLOVES & TOOLS", Slot::title), slot.and_then(key));
                                    items.into_iter().for_each(|i| sheet.card(r, i, false));
                                });
                            }
                        });
                    }
                });
            }
            if Slot::ALL.iter().all(|s| sheet.shown(*s).is_empty()) {
                root.spawn((Text::new(format!("Nothing called \"{}\"", screen.query)), text(20.0, 600, DIM), Node { position_type: PositionType::Absolute, left: px(30), top: px(210), ..default() }));
            }

            // Colourways and light.
            let swatch = |w: f32| Node { width: px(w), height: px(32), border: UiRect::all(px(2)), border_radius: BorderRadius::all(px(7)), flex_direction: FlexDirection::Column, justify_content: JustifyContent::FlexEnd, overflow: Overflow::clip(), ..default() };
            let edge = |worn: bool| BorderColor::all(if worn { Color::WHITE } else { Color::srgba(1.0, 1.0, 1.0, 0.10) });
            root.spawn(Node { width: percent(100), justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::FlexEnd, ..default() }).with_children(|r| {
                for (title, glove) in [("GLOVE COLOURWAY", true), ("GEAR COLOURWAY", false)] {
                    r.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(6), ..default() }).with_children(|r| {
                        r.spawn((Text::new(title), micro(12.5, CYAN)));
                        r.spawn(Node { column_gap: px(5), ..default() }).with_children(|r| {
                            for (i, s) in SKINS.iter().enumerate() {
                                let pick = if glove { Pick::GloveSkin(i) } else { Pick::LeftSkin(i) };
                                let worn = if glove { l.glove_skin } else { l.left_skin } as usize == i;
                                let have = p.has_skin(i);
                                let c = |v: [f32; 3]| Color::linear_rgb(v[0], v[1], v[2]).with_alpha(if have { 1.0 } else { 0.16 });
                                r.spawn((pick, Hovered(false), swatch(33.0), edge(worn), BackgroundColor(c(s.base)))).with_children(|r| {
                                    r.spawn((Node { width: percent(100), height: px(8), ..default() }, BackgroundColor(c(s.trim)), Pickable::IGNORE));
                                    r.spawn((Node { width: percent(100), height: px(4), ..default() }, BackgroundColor(c(s.glow)), Pickable::IGNORE));
                                });
                            }
                        });
                    });
                }
            });
            root.spawn(Node { width: percent(100), justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::FlexEnd, ..default() }).with_children(|r| {
                r.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(6), ..default() }).with_children(|r| {
                    r.spawn((Text::new("ACCENT & LIGHT"), micro(12.5, CYAN)));
                    r.spawn(Node { column_gap: px(4), align_items: AlignItems::Center, ..default() }).with_children(|r| {
                        for i in 0..ACCENTS {
                            let c = crate::models::accent(i);
                            r.spawn((Pick::Accent(i), Hovered(false), swatch(23.0), edge(l.accent == i), BackgroundColor(Color::linear_rgb(c[0] * 0.8, c[1] * 0.8, c[2] * 0.8))));
                        }
                        for (pick, on, label) in [(Pick::Glowing, l.glowing, format!("Glow {}", if l.glowing { "On" } else { "Off" })), (Pick::Cycle, l.cycle > 0, format!("Cycle {}", ["Off", "Slow", "Fast", "Wild"][l.cycle as usize % 4]))] {
                            r.spawn((
                                pick,
                                Hovered(false),
                                Node { height: px(32), width: px(104), margin: UiRect::left(px(8)), align_items: AlignItems::Center, justify_content: JustifyContent::Center, border: UiRect::all(px(1)), border_radius: BorderRadius::all(px(7)), ..default() },
                                BorderColor::all(if on { ORANGE } else { HAIR }),
                                BackgroundColor(if on { ORANGE.with_alpha(0.24) } else { GLASS }),
                            ))
                            .with_child((Text::new(label), ONE_LINE, text(15.0, 600, if on { PALE } else { DIM }), Pickable::IGNORE));
                        }
                    });
                });
                r.spawn(Node { flex_direction: FlexDirection::Column, align_items: AlignItems::FlexEnd, ..default() }).with_children(|r| {
                    r.spawn((Text::new(format!("COMBO FLOW UP TO +{}%", l.flow(level))), ONE_LINE, text(21.0, 700, ORANGE)));
                    r.spawn((Text::new(format!("+{FLOW}% with nothing on, over 50 s of combo")), ONE_LINE, text(14.5, 500, FAINT)));
                });
            });
        });
        detail(root, &screen, p, level);
    });
}

/// The card beside the runner.
#[derive(Component)]
pub struct Detail;

/// Whatever the pointer is on, or the glove that is worn: what it is, and how it compares
/// with what is worn in its place.
fn detail(root: &mut ChildSpawnerCommands, screen: &Screen, p: &shared::progress::Progress, level: u32) {
    let l = p.loadout;
    let over = screen.over.filter(|o| !matches!(o, Pick::Only(_) | Pick::Clear));
    let pick = over.or(screen.only.map(|s| wearing(&l, s))).unwrap_or(Pick::Glove(l.glove));
    let (name, info, c) = match screen.refused.filter(|r| over.is_none_or(|o| o == *r)) {
        Some(r) => {
            let (name, how) = describe(r);
            let need = match r {
                Pick::GloveSkin(_) | Pick::LeftSkin(_) => how,
                r => format!("Unlocks at level {}.", card(r).2),
            };
            (format!("{name} is locked"), format!("{need} Turn on Sandbox above to use it right now."), ORANGE)
        }
        None => {
            let (name, info) = describe(pick);
            (name, info, PALE)
        }
    };
    let worn = pick.slot().filter(|_| !card(pick).0.is_empty()).map(|s| wearing(&l, s));
    root.spawn((
        Detail,
        Node {
            position_type: PositionType::Absolute,
            right: px(28),
            bottom: px(26),
            width: percent(30.3),
            min_height: px(150),
            padding: UiRect::axes(px(26), px(20)),
            flex_direction: FlexDirection::Column,
            row_gap: px(7),
            border_radius: BorderRadius::all(px(ROUND + 4.0)),
            ..default()
        },
        MaterialNode(crate::glass::PAGE),
        Pickable::IGNORE,
    ))
    .with_children(|r| {
        r.spawn(Node { column_gap: px(14), align_items: AlignItems::Center, justify_content: JustifyContent::SpaceBetween, ..default() }).with_children(|r| {
            r.spawn((Text::new(name), ONE_LINE, text(26.0, 700, c)));
            let word = match worn {
                Some(w) if w == pick => ("WORN", ORANGE),
                Some(_) => ("COMPARED", CYAN),
                None => ("", FAINT),
            };
            r.spawn((Text::new(word.0), micro(12.0, word.1)));
        });
        r.spawn((Text::new(info), text(16.5, 400, DIM)));
        let Some(worn) = worn else { return };
        r.spawn(Node { width: percent(100), column_gap: px(20), margin: UiRect::top(px(7)), ..default() }).with_children(|r| {
            for ((label, new, most, unit, digits), (_, old, ..)) in measures(pick, l, level).into_iter().zip(measures(worn, l, level)) {
                r.spawn(Node { flex_grow: 1.0, flex_basis: px(0), flex_direction: FlexDirection::Column, row_gap: px(4), ..default() }).with_children(|r| {
                    r.spawn((Text::new(label), micro(11.5, FAINT)));
                    let d = new - old;
                    let good = if d > 0.0 { GREEN } else { RED };
                    let even = d.abs() < 0.5 * 0.1f32.powi(digits as i32);
                    r.spawn(Node { column_gap: px(8), align_items: AlignItems::Baseline, ..default() }).with_children(|r| {
                        r.spawn((Text::new(format!("{new:.digits$}{unit}")), ONE_LINE, text(20.0, 700, PALE)));
                        if !even {
                            r.spawn((Text::new(format!("{d:+.digits$}")), ONE_LINE, text(15.5, 600, good)));
                        }
                    });
                    // What both have, and what one has more.
                    let (node, back) = groove(5.0);
                    r.spawn((node, back)).with_children(|r| {
                        let part = |v: f32| percent((v / most).clamp(0.0, 1.0) * 100.0);
                        let bar = |w: Val, c: Color| (Node { position_type: PositionType::Absolute, width: w, height: percent(100), border_radius: BorderRadius::MAX, ..default() }, BackgroundColor(c));
                        if !even {
                            r.spawn(bar(part(new.max(old)), good));
                        }
                        r.spawn(bar(part(new.min(old)), PALE));
                    });
                });
            }
        });
    });
}

/// What is worn in a slot.
fn wearing(l: &Loadout, s: Slot) -> Pick {
    match s {
        Slot::RightArm => Pick::Glove(l.glove),
        Slot::LeftArm => Pick::Left(l.left),
        Slot::Back => Pick::Back(l.back),
        Slot::RightLeg => Pick::Leg(l.leg),
        Slot::LeftLeg => Pick::Hip(l.hip),
    }
}

fn build_reborn(commands: &mut Commands, p: &shared::progress::Progress, icons: &Icons) {
    let rl = p.reborn_loadout;
    let crimson = crate::ui::REBORN_CRIMSON;
    let rcyan = crate::ui::REBORN_CYAN;
    let rad = crate::ui::REBORN_ROUND;
    let lvl = p.level();
    commands
        .spawn((
            Root,
            Leaf(Vec2::new(-26.0, 0.0)),
            GlobalZIndex(10),
            Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() },
            Pickable::IGNORE,
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(28),
                    top: px(22),
                    bottom: px(22),
                    width: percent(62),
                    padding: UiRect::axes(px(28), px(22)),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(12),
                    border_radius: BorderRadius::all(px(rad)),
                    overflow: Overflow::scroll_y(),
                    ..default()
                },
                MaterialNode(crate::glass::PAGE),
            ))
            .with_children(|pane| {
                // Header + Sandbox Unlock Toggle
                pane.spawn(Node { width: percent(100), justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::FlexEnd, ..default() }).with_children(|hdr| {
                    hdr.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(4), ..default() }).with_children(|r| {
                        r.spawn(Node { column_gap: px(12), align_items: AlignItems::Center, ..default() }).with_children(|r| {
                            r.spawn((Node { width: px(38), height: px(3), border_radius: BorderRadius::MAX, ..default() }, BackgroundColor(crimson)));
                            r.spawn((Text::new(format!("CITY OF VERA  //  LEVEL {lvl}")), micro(12.0, rcyan)));
                        });
                        r.spawn((Text::new("REBORN KIT"), ONE_LINE, text(40.0, 700, PALE), LetterSpacing::Px(2.4)));
                    });
                    let sb = p.sandbox;
                    hdr.spawn((
                        Pick::Sandbox,
                        Hovered(false),
                        Node {
                            padding: UiRect::axes(px(14), px(8)),
                            column_gap: px(10),
                            align_items: AlignItems::Center,
                            border: UiRect::all(px(1.5)),
                            border_radius: BorderRadius::all(px(rad)),
                            ..default()
                        },
                        Glide::at(if sb { rcyan.with_alpha(0.20) } else { GLASS }, if sb { rcyan } else { crate::ui::REBORN_HAIR }),
                    ))
                    .with_children(|b| {
                        b.spawn((Text::new(if sb { "SANDBOX: ON" } else { "SANDBOX: OFF" }), micro(11.5, if sb { rcyan } else { DIM })));
                        switch(b, sb);
                    });
                });

                // 1. Glove Slot (Drifter vs Climber)
                pane.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(6), ..default() }).with_children(|sec| {
                    sec.spawn((Text::new("GLOVES"), micro(12.0, rcyan)));
                    sec.spawn(Node { width: percent(100), column_gap: px(10), ..default() }).with_children(|row| {
                        for g in RebornGlove::ALL {
                            let on = rl.glove == g;
                            let unlocked = p.has_reborn_glove(g);
                            let (back, edge) = if on { (crimson.with_alpha(0.20), crimson) } else { (GLASS, crate::ui::REBORN_HAIR.with_alpha(0.22)) };
                            row.spawn((
                                Pick::RebornGlove(g),
                                Hovered(false),
                                Worn(on),
                                Node {
                                    flex_grow: 1.0,
                                    flex_basis: px(0),
                                    padding: UiRect::all(px(12)),
                                    flex_direction: FlexDirection::Column,
                                    row_gap: px(4),
                                    border: UiRect::all(px(1.5)),
                                    border_radius: BorderRadius::all(px(rad)),
                                    ..default()
                                },
                                Glide::at(back, edge),
                            ))
                            .with_children(|c| {
                                c.spawn((Node { width: percent(100), justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Center, ..default() }, Pickable::IGNORE)).with_children(|top| {
                                    top.spawn((Text::new(g.name()), ONE_LINE, text(17.5, 700, if on { PALE } else if unlocked { DIM } else { FAINT }), Pickable::IGNORE));
                                    if on {
                                        top.spawn(icons.at(Icon::Tick, 13.0, crimson));
                                    } else if !unlocked {
                                        top.spawn((Text::new(format!("LV {}", g.level())), micro(10.5, FAINT)));
                                    }
                                });
                                c.spawn((Text::new(g.text()), text(12.5, 400, if on { PALE.with_alpha(0.86) } else { DIM }), Pickable::IGNORE));
                            });
                        }
                    });
                });

                // 2. Primary Mobility Gear (Left Arm / E) + Tier I/II/III pills
                pane.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(6), ..default() }).with_children(|sec| {
                    sec.spawn((Text::new("PRIMARY MOBILITY  [E]"), micro(12.0, rcyan)));
                    sec.spawn(Node { width: percent(100), flex_wrap: FlexWrap::Wrap, column_gap: px(10), row_gap: px(10), ..default() }).with_children(|grid| {
                        for pr in RebornPrimary::ALL {
                            let on = rl.primary == pr;
                            let unlocked = p.has_reborn_primary(pr);
                            let (back, edge) = if on { (crimson.with_alpha(0.20), crimson) } else { (GLASS, crate::ui::REBORN_HAIR.with_alpha(0.22)) };
                            let cur_tier = match pr {
                                RebornPrimary::YankGrappler => rl.yank_tier,
                                RebornPrimary::SwingGrappler => rl.swing_tier,
                                _ => 1,
                            };
                            grid.spawn((
                                Pick::RebornPrimary(pr),
                                Hovered(false),
                                Worn(on),
                                Node {
                                    width: percent(48.6),
                                    min_height: px(96),
                                    padding: UiRect::all(px(12)),
                                    flex_direction: FlexDirection::Column,
                                    justify_content: JustifyContent::SpaceBetween,
                                    row_gap: px(5),
                                    border: UiRect::all(px(1.5)),
                                    border_radius: BorderRadius::all(px(rad)),
                                    ..default()
                                },
                                Glide::at(back, edge),
                            ))
                            .with_children(|c| {
                                c.spawn((Node { width: percent(100), justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Center, ..default() }, Pickable::IGNORE)).with_children(|top| {
                                    top.spawn((Text::new(pr.name()), ONE_LINE, text(17.5, 700, if on { PALE } else if unlocked { DIM } else { FAINT }), Pickable::IGNORE));
                                    if pr.has_tiers() {
                                        top.spawn((Node { column_gap: px(5), align_items: AlignItems::Center, ..default() }, Pickable::IGNORE)).with_children(|tiers| {
                                            for t in 1..=3u8 {
                                                let t_on = cur_tier == t;
                                                let t_ok = p.has_reborn_tier(t);
                                                let lbl = match t { 1 => "I", 2 => "II", _ => "III" };
                                                tiers.spawn((
                                                    Pick::RebornTier(pr, t),
                                                    Hovered(false),
                                                    Worn(t_on),
                                                    Pickable::default(),
                                                    Node {
                                                        padding: UiRect::axes(px(10), px(4)),
                                                        border: UiRect::all(px(1.5)),
                                                        border_radius: BorderRadius::all(px(3)),
                                                        ..default()
                                                    },
                                                    Glide::at(
                                                        if t_on { rcyan.with_alpha(0.32) } else { Color::srgba(0.05, 0.08, 0.12, 0.65) },
                                                        if t_on { rcyan } else if t_ok { crate::ui::REBORN_HAIR } else { HAIR.with_alpha(0.22) },
                                                    ),
                                                ))
                                                .with_child((Text::new(lbl), micro(11.0, if t_on { PALE } else if t_ok { DIM } else { FAINT })));
                                            }
                                        });
                                    } else if !unlocked {
                                        top.spawn((Text::new(format!("LV {}", pr.level())), micro(10.5, FAINT)));
                                    }
                                });
                                if pr.has_tiers() {
                                    let t_lbl = match cur_tier { 1 => "I", 2 => "II", _ => "III" };
                                    let range_m = pr.tier_range_m(cur_tier);
                                    let lock_note = if p.has_reborn_tier(cur_tier) {
                                        String::new()
                                    } else {
                                        format!("  ·  LV {}", RebornPrimary::tier_level(cur_tier))
                                    };
                                    c.spawn((
                                        Text::new(format!("TIER {t_lbl}  ·  {cur_tier} CHARGES  ·  {range_m:.0} m{lock_note}")),
                                        micro(10.5, if on { rcyan } else if p.has_reborn_tier(cur_tier) { DIM } else { FAINT }),
                                    ));
                                }
                                c.spawn((Text::new(pr.text()), text(12.0, 400, if on { PALE.with_alpha(0.84) } else { DIM }), Pickable::IGNORE));
                            });
                        }
                    });
                });

                // 3. Cable & Traversal Slot (R)
                pane.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(6), ..default() }).with_children(|sec| {
                    sec.spawn((Text::new("CABLE & TRAVERSAL  [R]"), micro(12.0, rcyan)));
                    sec.spawn(Node { width: percent(100), column_gap: px(10), ..default() }).with_children(|row| {
                        for cb in RebornCable::ALL {
                            let on = rl.cable == cb;
                            let unlocked = p.has_reborn_cable(cb);
                            let (back, edge) = if on { (rcyan.with_alpha(0.18), rcyan) } else { (GLASS, crate::ui::REBORN_HAIR.with_alpha(0.22)) };
                            row.spawn((
                                Pick::RebornCable(cb),
                                Hovered(false),
                                Worn(on),
                                Node {
                                    flex_grow: 1.0,
                                    flex_basis: px(0),
                                    padding: UiRect::all(px(12)),
                                    flex_direction: FlexDirection::Column,
                                    row_gap: px(4),
                                    border: UiRect::all(px(1.5)),
                                    border_radius: BorderRadius::all(px(rad)),
                                    ..default()
                                },
                                Glide::at(back, edge),
                            ))
                            .with_children(|c| {
                                c.spawn((Node { width: percent(100), justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Center, ..default() }, Pickable::IGNORE)).with_children(|top| {
                                    top.spawn((Text::new(cb.name()), ONE_LINE, text(17.0, 700, if on { PALE } else if unlocked { DIM } else { FAINT }), Pickable::IGNORE));
                                    if on {
                                        top.spawn(icons.at(Icon::Tick, 13.0, rcyan));
                                    } else if !unlocked {
                                        top.spawn((Text::new(format!("LV {}", cb.level())), micro(10.5, FAINT)));
                                    }
                                });
                                c.spawn((Text::new(cb.text()), text(12.0, 400, if on { PALE.with_alpha(0.84) } else { DIM }), Pickable::IGNORE));
                            });
                        }
                    });
                });

                // 4. Utility Slot (V Binoculars / X Adrenaline Surge)
                pane.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(6), ..default() }).with_children(|sec| {
                    sec.spawn((Text::new("UTILITY  [V / X]"), micro(12.0, rcyan)));
                    sec.spawn(Node { width: percent(100), column_gap: px(10), ..default() }).with_children(|grid| {
                        for g in RebornGear::ALL {
                            let on = rl.has(g);
                            let (back, edge) = if on { (crimson.with_alpha(0.16), crimson) } else { (GLASS, crate::ui::REBORN_HAIR.with_alpha(0.20)) };
                            grid.spawn((
                                Pick::Reborn(g),
                                Hovered(false),
                                Worn(on),
                                Node {
                                    flex_grow: 1.0,
                                    flex_basis: px(0),
                                    padding: UiRect::all(px(11)),
                                    flex_direction: FlexDirection::Column,
                                    row_gap: px(4),
                                    border: UiRect::all(px(1.5)),
                                    border_radius: BorderRadius::all(px(rad)),
                                    ..default()
                                },
                                Glide::at(back, edge),
                            ))
                            .with_children(|c| {
                                c.spawn((Node { width: percent(100), justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Center, ..default() }, Pickable::IGNORE)).with_children(|top| {
                                    top.spawn((Node { column_gap: px(8), align_items: AlignItems::Center, ..default() }, Pickable::IGNORE)).with_children(|l| {
                                        key_cap(l, g.key_hint(), 11.5, if on { rcyan } else { FAINT });
                                        l.spawn((Text::new(g.title()), ONE_LINE, text(16.0, 700, if on { PALE } else { DIM }), Pickable::IGNORE));
                                    });
                                    switch(top, on);
                                });
                                c.spawn((Text::new(g.text()), text(11.5, 400, if on { PALE.with_alpha(0.84) } else { DIM }), Pickable::IGNORE));
                            });
                        }
                    });
                });

                // Runner Skins (no Legacy item references!)
                pane.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(6), ..default() }).with_children(|s| {
                    s.spawn((Text::new("RUNNER STYLE"), micro(12.0, CYAN)));
                    s.spawn(Node { width: percent(100), flex_wrap: FlexWrap::Wrap, column_gap: px(8), row_gap: px(8), ..default() }).with_children(|row| {
                        for (idx, skin) in SKINS.iter().enumerate() {
                            let picked = rl.runner_skin as usize == idx;
                            let sw = Color::linear_rgb(skin.base[0], skin.base[1], skin.base[2]);
                            let (back, edge) = if picked { (CYAN.with_alpha(0.18), CYAN) } else { (GLASS, HAIR.with_alpha(0.12)) };
                            row.spawn((
                                Pick::RebornSkin(idx),
                                Hovered(false),
                                Worn(picked),
                                Node {
                                    padding: UiRect::axes(px(10), px(6)),
                                    column_gap: px(7),
                                    align_items: AlignItems::Center,
                                    border: UiRect::all(px(1)),
                                    border_radius: BorderRadius::all(px(SNUG)),
                                    ..default()
                                },
                                Glide::at(back, edge),
                            ))
                            .with_children(|chip| {
                                chip.spawn((Node { width: px(14), height: px(14), border_radius: BorderRadius::MAX, border: UiRect::all(px(1)), ..default() }, BackgroundColor(sw), BorderColor::all(Color::WHITE.with_alpha(0.35)), Pickable::IGNORE));
                                chip.spawn((Text::new(skin.name), ONE_LINE, text(13.0, 600, if picked { Color::WHITE } else { DIM }), Pickable::IGNORE));
                                if picked {
                                    chip.spawn(icons.at(Icon::Tick, 11.0, CYAN));
                                }
                            });
                        }
                    });
                });

                // Accent Swatches
                pane.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(6), ..default() }).with_children(|a| {
                    a.spawn((Text::new("VISOR & TRIM ACCENT"), micro(12.0, CYAN)));
                    a.spawn(Node { column_gap: px(7), flex_wrap: FlexWrap::Wrap, ..default() }).with_children(|row| {
                        for i in 0..ACCENTS {
                            let picked = rl.accent == i;
                            let hue = (i as f32 / ACCENTS as f32) * 360.0;
                            let col = Color::hsl(hue, 0.90, 0.56);
                            row.spawn((
                                Pick::RebornAccent(i),
                                Hovered(false),
                                Node {
                                    width: px(24),
                                    height: px(24),
                                    border_radius: BorderRadius::MAX,
                                    border: UiRect::all(px(if picked { 2.5 } else { 1.0 })),
                                    ..default()
                                },
                                BackgroundColor(col),
                                BorderColor::all(if picked { Color::WHITE } else { HAIR.with_alpha(0.25) }),
                            ));
                        }
                    });
                });

                pane.spawn((Text::new("Press Tab or Esc to close"), text(13.5, 500, FAINT)));
            });
        });
}

/// Put the runner on show while this is open.
pub fn stage(
    menu: Res<Menu>,
    mut screen: ResMut<Screen>,
    args: Res<crate::args::Args>,
    state: Res<State<crate::session::Screen>>,
    mut player: ResMut<crate::player::Player>,
) {
    let open = menu.page == Page::Loadout && *state.get() == crate::session::Screen::Playing;
    if !open {
        if player.showroom.is_some() {
            player.showroom = None;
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
            Some("loadoutglove") => screen.only = Some(Slot::RightArm),
            Some("loadoutleg") => screen.only = Some(Slot::RightLeg),
            _ => {}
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
    active_mode: Option<Res<crate::modes_client::ActiveMode>>,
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
    // Child tier buttons (`I` / `II` / `III`) sit inside primary cards, so prefer them
    // over the parent card when both report hovered.
    let over = picks
        .iter()
        .filter(|(_, h)| h.0)
        .max_by_key(|(p, _)| if matches!(p, Pick::RebornTier(..)) { 2u8 } else { 1u8 })
        .map(|(p, _)| *p);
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
        Pick::RebornGlove(g) if p.has_reborn_glove(g) => {
            p.reborn_loadout.glove = g;
            true
        }
        Pick::RebornPrimary(pr) if p.has_reborn_primary(pr) => {
            p.reborn_loadout.primary = pr;
            true
        }
        Pick::RebornTier(pr, t) if p.has_reborn_primary(pr) && p.has_reborn_tier(t) => {
            p.reborn_loadout.primary = pr;
            p.reborn_loadout.set_tier(pr, t);
            true
        }
        Pick::RebornCable(cb) if p.has_reborn_cable(cb) => {
            p.reborn_loadout.cable = cb;
            true
        }
        Pick::Reborn(g) if p.has_reborn_utility(g) => {
            p.reborn_loadout.toggle(g);
            true
        }
        Pick::RebornSkin(i) => {
            p.reborn_loadout.runner_skin = (i % SKINS.len()) as u8;
            true
        }
        Pick::RebornAccent(i) => {
            p.reborn_loadout.accent = i % ACCENTS;
            true
        }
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
            if active_mode.as_ref().is_some_and(|a| a.is_ranked()) {
                false
            } else {
                p.sandbox = !p.sandbox;
                p.repair_reborn();
                true
            }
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
        for t in ["RIGHT ARM", "GLOVES & TOOLS", "LEFT ARM", "E", "BACK", "R", "RIGHT LEG", "V", "LEFT LEG", "X", "GLOVE COLOURWAY", "GEAR COLOURWAY", "ACCENT & LIGHT", "COMBO FLOW UP TO +295%"] {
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

    #[test]
    fn reborn_sandbox_unlocks_and_equips_yank_and_swing_tiers_ii_and_iii() {
        let mut g = Game::playing();
        {
            let city = shared::city::City::generate_mode(shared::DEFAULT_SEED, GameMode::Reborn);
            g.app.insert_resource(crate::city_view::CityRes::new(city));
            g.app.world_mut().resource_mut::<Settings>().gameplay.mode = GameMode::Reborn;
        }
        g.frames(2);
        g.tap(KeyCode::Tab);
        g.frames(3);
        assert!(g.sees("REBORN KIT"));
        assert!(g.sees("SANDBOX: OFF"));
        g.click("SANDBOX: OFF");
        g.frames(2);
        assert!(g.sees("SANDBOX: ON"));

        let click_pick = |g: &mut Game, want: Pick| {
            let e = g.app.world_mut().query::<(Entity, &Pick)>().iter(g.app.world()).find(|p| *p.1 == want).unwrap().0;
            let at = g.place(e).unwrap().center();
            g.click_at(at, MouseButton::Left);
            g.frames(2);
        };
        for (primary, tier) in [
            (RebornPrimary::YankGrappler, 2u8),
            (RebornPrimary::YankGrappler, 3u8),
            (RebornPrimary::SwingGrappler, 2u8),
            (RebornPrimary::SwingGrappler, 3u8),
        ] {
            click_pick(&mut g, Pick::RebornTier(primary, tier));
            let rl = g.app.world().resource::<Profile>().data.reborn_loadout;
            assert_eq!(rl.primary, primary);
            assert_eq!(rl.primary_tier(), tier);
            assert_eq!(rl.max_air_charges(), tier);
            assert_eq!(g.player().sim.reborn_loadout.primary, primary);
            assert_eq!(g.player().sim.reborn_loadout.primary_tier(), tier);
            assert_eq!(g.player().sim.reborn_air_charges_left(), (tier, tier));
        }
    }
}
