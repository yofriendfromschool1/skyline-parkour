//! The loadout screen: three slots, colourways, level and the sandbox switch.

use crate::audio::{Sfx, Sounds, play};
use crate::binds::Action;
use crate::hud::{CYAN, ORANGE, text};
use crate::menu::{Menu, Page};
use crate::player::Focus;
use crate::profile::Profile;
use crate::settings::Settings;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use shared::loadout::{BackGear, Glove, LeftGear, SKINS};
use shared::progress::level_of;

#[derive(Component)]
pub struct Root;

#[derive(Component, Clone, Copy, PartialEq, Debug)]
pub enum Pick {
    Glove(Glove),
    Left(LeftGear),
    Back(BackGear),
    GloveSkin(usize),
    LeftSkin(usize),
    Sandbox,
}

#[derive(Resource, Default)]
pub struct Screen {
    over: Option<Pick>,
    built: bool,
}

pub fn toggle(
    mut menu: ResMut<Menu>,
    focus: Res<Focus>,
    settings: Res<Settings>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
) {
    if settings.binds.just_pressed(Action::GearLoadout, &keys, &mouse) {
        if focus.game {
            menu.open(Page::Loadout);
        } else if menu.page == Page::Loadout {
            menu.open(Page::Closed);
        }
    }
}

fn describe(p: Pick) -> (String, String) {
    match p {
        Pick::Glove(g) => (g.name().into(), g.text().into()),
        Pick::Left(g) => (g.name().into(), g.text().into()),
        Pick::Back(g) => (g.name().into(), g.text().into()),
        Pick::GloveSkin(i) | Pick::LeftSkin(i) => {
            let s = &SKINS[i];
            let need = s.needs.map_or("Yours from the start.".to_string(), |(r, n)| {
                format!("Find {n} {} stash bag{}.", format!("{r:?}").to_lowercase(), if n == 1 { "" } else { "s" })
            });
            (s.name.into(), need)
        }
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
    let pale = Color::srgba(0.90, 0.94, 1.0, 0.9);
    let faint = Color::srgba(0.85, 0.92, 1.0, 0.62);
    let glass = Color::srgba(1.0, 1.0, 1.0, 0.07);

    commands
        .spawn((
            Root,
            GlobalZIndex(10),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                padding: UiRect::axes(px(84), px(56)),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                ..default()
            },
            BackgroundColor(Color::srgba(0.012, 0.028, 0.055, 0.80)),
        ))
        .with_children(|root| {
            // Header: title, level, sandbox.
            root.spawn(Node { width: percent(100), justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::FlexEnd, ..default() }).with_children(|r| {
                r.spawn(Node { flex_direction: FlexDirection::Column, ..default() }).with_children(|r| {
                    r.spawn((Text::new("LOADOUT"), text(78.0, 700, Color::WHITE)));
                    r.spawn((Text::new(format!("{} or Escape closes", settings.binds.short(Action::GearLoadout))), text(19.0, 500, faint)));
                });
                r.spawn(Node { flex_direction: FlexDirection::Column, align_items: AlignItems::FlexEnd, row_gap: px(9), ..default() }).with_children(|r| {
                    r.spawn((Text::new(format!("{}   Level {level}", settings.player.name)), text(31.0, 700, Color::WHITE)));
                    r.spawn((Node { width: px(380), height: px(9), border_radius: BorderRadius::MAX, ..default() }, BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.14))))
                        .with_child((Node { width: percent(k * 100.0), height: percent(100), border_radius: BorderRadius::MAX, ..default() }, BackgroundColor(ORANGE)));
                    r.spawn((
                        Text::new(format!("{} XP    bags {} common  {} rare  {} epic", p.xp, p.common, p.rare, p.epic)),
                        text(18.0, 500, faint),
                    ));
                    let on = p.sandbox;
                    r.spawn((
                        Pick::Sandbox,
                        Hovered(false),
                        Node { padding: UiRect::axes(px(16), px(9)), border_radius: BorderRadius::all(px(6)), margin: UiRect::top(px(4)), ..default() },
                        BackgroundColor(if on { ORANGE.with_alpha(0.9) } else { glass }),
                    ))
                    .with_child((Text::new(if on { "Sandbox Unlock All: ON" } else { "Sandbox Unlock All: OFF" }), text(20.0, 700, Color::WHITE), Pickable::IGNORE));
                });
            });

            // Three slots side by side.
            root.spawn(Node { width: percent(100), column_gap: px(26), align_items: AlignItems::FlexStart, ..default() }).with_children(|r| {
                let gloves: Vec<_> = Glove::ALL.iter().map(|g| (Pick::Glove(*g), g.name(), g.level(), p.has_glove(*g), l.glove == *g)).collect();
                let lefts: Vec<_> = LeftGear::ALL.iter().map(|g| (Pick::Left(*g), g.name(), g.level(), p.has_left(*g), l.left == *g)).collect();
                let backs: Vec<_> = BackGear::ALL.iter().map(|g| (Pick::Back(*g), g.name(), g.level(), p.has_back(*g), l.back == *g)).collect();
                let key = |a| format!("   {}", settings.binds.short(a));
                for (title, items) in [
                    ("RIGHT ARM".to_string(), gloves),
                    (format!("LEFT ARM{}", key(Action::UseLeftArmGear)), lefts),
                    (format!("BACK AND LEGS{}", key(Action::UseBackGear)), backs),
                ] {
                    r.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(9), flex_grow: 1.0, flex_basis: px(0), ..default() }).with_children(|r| {
                        r.spawn((Text::new(title), text(22.0, 700, CYAN), Node { margin: UiRect::bottom(px(4)), ..default() }));
                        for (pick, name, need, have, worn) in items {
                            let hot = over == Some(pick) && have;
                            r.spawn((
                                pick,
                                Hovered(false),
                                Node {
                                    width: percent(100),
                                    height: px(66),
                                    padding: UiRect::horizontal(px(18)),
                                    align_items: AlignItems::Center,
                                    justify_content: JustifyContent::SpaceBetween,
                                    border: UiRect::left(px(5)),
                                    border_radius: BorderRadius::all(px(4)),
                                    ..default()
                                },
                                BorderColor::all(if worn { ORANGE } else { Color::NONE }),
                                BackgroundColor(if worn { Color::srgba(1.0, 0.45, 0.12, 0.22) } else if hot { Color::srgba(1.0, 1.0, 1.0, 0.17) } else { glass }),
                            ))
                            .with_children(|r| {
                                r.spawn((Text::new(name), text(26.0, 600, if have { Color::WHITE } else { Color::srgba(0.8, 0.86, 0.92, 0.42) }), Pickable::IGNORE));
                                let (tag, c) = if worn {
                                    ("equipped".to_string(), ORANGE)
                                } else if have {
                                    (String::new(), pale)
                                } else {
                                    (format!("level {need}"), Color::srgba(0.8, 0.86, 0.92, 0.55))
                                };
                                r.spawn((Text::new(tag), text(18.0, 600, c), Pickable::IGNORE));
                            });
                        }
                    });
                }
            });

            // Colourways.
            root.spawn(Node { width: percent(100), column_gap: px(60), ..default() }).with_children(|r| {
                for (title, glove) in [("GLOVE COLOURWAY", true), ("LEFT-ARM COLOURWAY", false)] {
                    r.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(11), ..default() }).with_children(|r| {
                        r.spawn((Text::new(title), text(22.0, 700, CYAN)));
                        r.spawn(Node { column_gap: px(11), ..default() }).with_children(|r| {
                            for (i, s) in SKINS.iter().enumerate() {
                                let pick = if glove { Pick::GloveSkin(i) } else { Pick::LeftSkin(i) };
                                let worn = if glove { l.glove_skin } else { l.left_skin } as usize == i;
                                let have = p.has_skin(i);
                                let c = |v: [f32; 3]| Color::linear_rgb(v[0], v[1], v[2]).with_alpha(if have { 1.0 } else { 0.16 });
                                r.spawn((
                                    pick,
                                    Hovered(false),
                                    Node {
                                        width: px(60),
                                        height: px(60),
                                        border: UiRect::all(px(4)),
                                        border_radius: BorderRadius::all(px(7)),
                                        flex_direction: FlexDirection::Column,
                                        justify_content: JustifyContent::FlexEnd,
                                        overflow: Overflow::clip(),
                                        ..default()
                                    },
                                    BorderColor::all(if worn { ORANGE } else if over == Some(pick) { Color::WHITE } else { Color::srgba(1.0, 1.0, 1.0, 0.15) }),
                                    BackgroundColor(c(s.base)),
                                ))
                                .with_children(|r| {
                                    r.spawn((Node { width: percent(100), height: px(13), ..default() }, BackgroundColor(c(s.trim)), Pickable::IGNORE));
                                    r.spawn((Node { width: percent(100), height: px(6), ..default() }, BackgroundColor(c(s.glow)), Pickable::IGNORE));
                                });
                            }
                        });
                    });
                }
            });

            // What the pointer is on, or what is worn.
            let (name, info) = describe(over.unwrap_or(Pick::Left(l.left)));
            root.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(4), height: px(74), ..default() }).with_children(|r| {
                r.spawn((Text::new(name), text(30.0, 700, Color::WHITE)));
                r.spawn((Text::new(info), text(22.0, 500, pale)));
            });
        });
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
        if screen.over.is_some() {
            screen.over = None;
        }
        return;
    }
    let over = picks.iter().find(|(_, h)| h.0).map(|(p, _)| *p);
    if screen.over != over {
        screen.over = over;
    }
    let Some(pick) = over.filter(|_| mouse.just_pressed(MouseButton::Left)) else { return };
    let p = &mut profile.data;
    let mut l = p.loadout;
    let ok = match pick {
        Pick::Glove(g) if p.has_glove(g) => {
            l.glove = g;
            true
        }
        Pick::Left(g) if p.has_left(g) => {
            l.left = g;
            true
        }
        Pick::Back(g) if p.has_back(g) => {
            l.back = g;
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
    play(&mut commands, &sounds, if ok { Sfx::Click } else { Sfx::Miss }, settings.audio.master * settings.audio.sfx, if ok { 1.1 } else { 1.0 });
}
