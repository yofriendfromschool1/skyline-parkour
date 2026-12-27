//! Gear & Gloves: four slots, colourways, level and the sandbox switch. It leaves
//! the bottom of the view clear, so the hands show every change as it is made.

use crate::audio::{Sfx, Sounds, play};
use crate::binds::Action;
use crate::hud::{CYAN, ORANGE, text};
use crate::menu::{Menu, Page};
use crate::player::Focus;
use crate::profile::Profile;
use crate::settings::Settings;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use shared::loadout::{BackGear, Glove, LeftGear, LegGear, Loadout, SKINS};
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
    GloveSkin(usize),
    LeftSkin(usize),
    Sandbox,
}

#[derive(Resource, Default)]
pub struct Screen {
    over: Option<Pick>,
    /// The locked item last clicked, to say what would open it.
    refused: Option<Pick>,
    built: bool,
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
fn stats(p: Pick) -> String {
    let tune = Tuning::default();
    let pct = |v: f32| format!("{:.0}%", v * 100.0);
    match p {
        Pick::Glove(glove) => {
            let k = Loadout { glove, ..default() }.perks();
            format!("Climb {}  Wallrun {}  Slide {}", pct(k.climb), pct(k.wallrun), pct(k.slide))
        }
        Pick::Left(left) => match left {
            LeftGear::None => "Flow and XP 120%".into(),
            LeftGear::Pulse => format!("{} charges, +{:.1} m/s each", tune.pulse_charges, tune.pulse_push),
            LeftGear::Grappler => format!("Range {:.0} m, up to {:.0} at speed", tune.hook_range, tune.hook_range_max),
            LeftGear::MagRail | LeftGear::Clamp => format!("Wallrun time {}", pct(Loadout { left, ..default() }.perks().wallrun)),
        },
        Pick::Back(back) => match back {
            BackGear::None => "No extras".into(),
            BackGear::Glider => format!("{:.0} s of glide", tune.glide_time),
            BackGear::Overdrive => format!("Up to {:.0} s in, wait {:.0} to {:.0} s", tune.overdrive_time, tune.overdrive_cd_min, tune.overdrive_cd),
BackGear::Wingsuit => format!("{:.0} s of flight", tune.wing_time),
            BackGear::Resetter => "Once per airtime".into(),
            BackGear::Springs => format!("{} pads, {:.0} m up", shared::protocol::MAX_SPRINGS, tune.spring_pad.powi(2) / (2.0 * tune.gravity_up)),
        },
        Pick::Leg(leg) => match leg {
            LegGear::None => "No extras".into(),
            LegGear::Impact => format!("Falls {:.0} m shorter", Loadout { leg, ..default() }.perks().landing),
            LegGear::Thrusters => "Crouch + Jump in midair".into(),
            LegGear::Phase => format!("{:.0} m, every {:.0} s", tune.blink_range, tune.blink_cd),
        },
        _ => String::new(),
    }
}

/// Name and one line about whatever is under the pointer.
fn describe(p: Pick) -> (String, String) {
    match p {
        Pick::Glove(g) => {
            let tune = Tuning::default();
            let k = Loadout { glove: g, ..default() }.perks();
            let boost = boost_height(&tune, tune.wcb_min, 1.2, k.climb);
            (g.name().into(), format!("{} Crisp climb boost {boost:.1} m, wallrun {:.2} s.", g.text(), tune.wallrun_time * k.wallrun))
        }
        Pick::Left(g) => (g.name().into(), g.text().into()),
        Pick::Back(g) => (g.name().into(), g.text().into()),
        Pick::Leg(g) => (g.name().into(), g.text().into()),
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
                height: px(866),
                padding: UiRect::new(px(84), px(84), px(30), px(16)),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                border: UiRect::bottom(px(3)),
                ..default()
            },
            BorderColor::all(CYAN.with_alpha(0.55)),
            BackgroundColor(Color::srgba(0.012, 0.028, 0.055, 0.93)),
        ))
        .with_children(|root| {
            // Header: title and level.
            root.spawn(Node { width: percent(100), justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::FlexEnd, ..default() }).with_children(|r| {
                r.spawn(Node { flex_direction: FlexDirection::Column, ..default() }).with_children(|r| {
                    r.spawn((Text::new("GEAR & GLOVES"), text(66.0, 700, Color::WHITE)));
                    r.spawn((Text::new(format!("Click to equip. {} or Escape goes back to the game", settings.binds.short(Action::Loadout))), text(19.0, 500, faint)));
                });
                r.spawn(Node { flex_direction: FlexDirection::Column, align_items: AlignItems::FlexEnd, row_gap: px(8), ..default() }).with_children(|r| {
                    r.spawn((Text::new(format!("{}   Level {level}", settings.player.name)), text(29.0, 700, Color::WHITE)));
                    r.spawn((Node { width: px(380), height: px(9), border_radius: BorderRadius::MAX, ..default() }, BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.14))))
                        .with_child((Node { width: percent(k * 100.0), height: percent(100), border_radius: BorderRadius::MAX, ..default() }, BackgroundColor(ORANGE)));
                    r.spawn((
                        Text::new(format!("{} XP    bags {} common  {} rare  {} epic", p.xp, p.common, p.rare, p.epic)),
                        text(18.0, 500, faint),
                    ));
                });
            });

            // The sandbox switch, right across the top.
            let on = p.sandbox;
            root.spawn((
                Pick::Sandbox,
                Hovered(false),
                Node {
                    width: percent(100),
                    height: px(56),
                    padding: UiRect::horizontal(px(20)),
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::SpaceBetween,
                    border: UiRect::all(px(2)),
                    border_radius: BorderRadius::all(px(6)),
                    ..default()
                },
                BorderColor::all(if over == Some(Pick::Sandbox) { Color::WHITE } else { ORANGE }),
                BackgroundColor(ORANGE.with_alpha(if on { 0.62 } else { 0.10 })),
            ))
            .with_children(|r| {
                r.spawn((Node { align_items: AlignItems::Center, column_gap: px(18), ..default() }, Pickable::IGNORE)).with_children(|r| {
                    // A switch: the knob sits where the state is.
                    r.spawn((
                        Node { width: px(58), height: px(28), padding: UiRect::all(px(4)), justify_content: if on { JustifyContent::FlexEnd } else { JustifyContent::FlexStart }, border_radius: BorderRadius::MAX, ..default() },
                        BackgroundColor(if on { Color::srgba(1.0, 1.0, 1.0, 0.92) } else { Color::srgba(1.0, 1.0, 1.0, 0.22) }),
                        Pickable::IGNORE,
                    ))
                    .with_child((Node { width: px(20), height: px(20), border_radius: BorderRadius::MAX, ..default() }, BackgroundColor(if on { ORANGE } else { Color::WHITE }), Pickable::IGNORE));
                    r.spawn((Text::new(format!("Sandbox: Unlock All Gear   {}", if on { "ON" } else { "OFF" })), text(25.0, 700, Color::WHITE), Pickable::IGNORE));
                });
                r.spawn((
                    Text::new(if on { "Everything can be equipped. Your real level is untouched" } else { "Click to equip and try everything right now" }),
                    text(19.0, 500, if on { Color::WHITE } else { pale }),
                    Pickable::IGNORE,
                ));
            });

            // Four slots side by side.
            root.spawn(Node { width: percent(100), column_gap: px(20), align_items: AlignItems::FlexStart, ..default() }).with_children(|r| {
                let gloves: Vec<_> = Glove::ALL.iter().map(|g| (Pick::Glove(*g), g.name(), g.level(), p.has_glove(*g), l.glove == *g)).collect();
                let lefts: Vec<_> = LeftGear::ALL.iter().map(|g| (Pick::Left(*g), g.name(), g.level(), p.has_left(*g), l.left == *g)).collect();
                let backs: Vec<_> = BackGear::ALL.iter().map(|g| (Pick::Back(*g), g.name(), g.level(), p.has_back(*g), l.back == *g)).collect();
                let legs: Vec<_> = LegGear::ALL.iter().map(|g| (Pick::Leg(*g), g.name(), g.level(), p.has_leg(*g), l.leg == *g)).collect();
                let key = |a| format!("   [{}]", settings.binds.short(a));
                for (title, items) in [
                    ("RIGHT ARM: GLOVES".to_string(), gloves),
                    (format!("LEFT ARM: TOOL{}", key(Action::UseLeftArmGear)), lefts),
                    (format!("BACK{}", key(Action::UseBackGear)), backs),
                    (format!("LEGS{}", key(Action::UseLegGear)), legs),
                ] {
                    r.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(7), flex_grow: 1.0, flex_basis: px(0), ..default() }).with_children(|r| {
                        r.spawn((Text::new(title), text(22.0, 700, CYAN), Node { margin: UiRect::bottom(px(2)), ..default() }));
                        for (pick, name, need, have, worn) in items {
                            let hot = over == Some(pick) && have;
                            r.spawn((
                                pick,
                                Hovered(false),
                                Node {
                                    width: percent(100),
                                    height: px(58),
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
                                r.spawn((Node { flex_direction: FlexDirection::Column, ..default() }, Pickable::IGNORE)).with_children(|r| {
                                    r.spawn((Text::new(name), text(24.0, 600, if have { Color::WHITE } else { Color::srgba(0.8, 0.86, 0.92, 0.50) }), Pickable::IGNORE));
                                    r.spawn((Text::new(stats(pick)), text(16.0, 500, if have { pale } else { Color::srgba(0.8, 0.86, 0.92, 0.45) }), Pickable::IGNORE));
                                });
                                let (tag, c) = if worn {
                                    ("EQUIPPED".to_string(), Color::srgb(1.0, 0.72, 0.45))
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
                    r.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(7), ..default() }).with_children(|r| {
                        r.spawn((Text::new(title), text(20.0, 700, CYAN)));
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
                                        width: px(52),
                                        height: px(52),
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
            let (name, info, c) = match screen.refused.filter(|r| over.is_none_or(|o| o == *r)) {
                Some(r) => {
                    let (name, how) = describe(r);
                    let need = match r {
                        Pick::Glove(g) => format!("Unlocks at level {}.", g.level()),
                        Pick::Left(g) => format!("Unlocks at level {}.", g.level()),
                        Pick::Back(g) => format!("Unlocks at level {}.", g.level()),
                        Pick::Leg(g) => format!("Unlocks at level {}.", g.level()),
                        _ => how,
                    };
                    (format!("{name} is locked"), format!("{need} Turn on Sandbox above to use it right now."), ORANGE)
                }
                None => {
                    let (name, info) = describe(over.unwrap_or(Pick::Glove(l.glove)));
                    (name, info, pale)
                }
            };
            root.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(2), height: px(62), ..default() }).with_children(|r| {
                r.spawn((Text::new(name), text(26.0, 700, if c == ORANGE { ORANGE } else { Color::WHITE })));
                r.spawn((Text::new(info), text(20.0, 500, pale)));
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
        Pick::Leg(g) if p.has_leg(g) => {
            l.leg = g;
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
    play(&mut commands, &sounds, if ok { Sfx::Click } else { Sfx::Miss }, settings.audio.master * settings.audio.sfx, if ok { 1.1 } else { 1.0 });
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
        for t in ["RIGHT ARM: GLOVES", "LEFT ARM: TOOL", "BACK   [R]", "LEGS   [V]", "GLOVE COLOURWAY", "LEFT-ARM COLOURWAY"] {
            assert!(g.sees(t), "{t}");
        }
        for t in ["Climb 76%  Wallrun 80%  Slide 100%", "Climb 100%  Wallrun 100%  Slide 100%", "Climb 124%  Wallrun 115%  Slide 100%", "Climb 152%  Wallrun 130%  Slide 120%", "Climb 181%  Wallrun 150%  Slide 130%", "Climb 221%  Wallrun 170%  Slide 140%"] {
            assert!(g.sees(t), "{t}");
        }
        // A beginner's click on something locked says why, and what to do.
        g.click("Vanguard Master Gloves");
        assert_eq!(worn(&g).glove, Glove::Wraps);
        assert!(g.sees("Vanguard Master Gloves is locked") && g.sees("Unlocks at level 20. Turn on Sandbox above"));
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
        for back in BackGear::ALL.iter().rev() {
            let at = g.texts().into_iter().filter(|t| t.1 == back.name()).map(|t| t.2.center()).min_by(|a, b| a.x.total_cmp(&b.x)).unwrap();
            g.click_at(at, MouseButton::Left);
            assert_eq!((worn(&g).back, g.player().sim.loadout.back), (*back, *back));
        }
        for leg in LegGear::ALL.iter().rev() {
            // "Nothing" is in two columns: take the one further right.
            let at = g.texts().into_iter().filter(|t| t.1 == leg.name()).map(|t| t.2.center()).max_by(|a, b| a.x.total_cmp(&b.x)).unwrap();
            g.click_at(at, MouseButton::Left);
            assert_eq!((worn(&g).leg, g.player().sim.loadout.leg), (*leg, *leg));
        }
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
        assert_eq!(worn(&g), Loadout { glove: Glove::Bare, ..default() });
    }

    #[test]
    fn everything_fits_above_the_hands() {
        for size in [UVec2::new(1280, 720), UVec2::new(1600, 900), UVec2::new(3440, 1440)] {
            let mut g = Game::sized(size);
            {
                let mut p = g.app.world_mut().resource_mut::<Profile>();
                p.data.sandbox = true;
                p.data.loadout.glove = Glove::Vanguard;
            }
            g.tap(KeyCode::Tab);
            g.frames(3);
            let lines: Vec<(String, Rect)> = g.texts().into_iter().map(|t| (t.1, t.2)).collect();
            assert!(lines.len() > 40);
            // Longest name, longest numbers, and the tag that says it is on: one line.
            let worst = lines.iter().find(|l| l.0.starts_with("Climb 221%")).expect("no numbers for the best gloves").1;
            assert!(worst.height() < 24.0 * size.y as f32 / 1080.0, "it wraps at {size}: {worst:?}");
            let clear = size.y as f32 * 0.81;
            for (i, (t, r)) in lines.iter().enumerate() {
                assert!(r.min.x > 0.0 && r.max.x < size.x as f32 && r.min.y > 0.0 && r.max.y < clear, "\"{t}\" at {size}: {r:?}");
                for (u, q) in &lines[i + 1..] {
                    let o = r.intersect(*q).size();
                    assert!(o.x <= 1.0 || o.y <= 3.0, "\"{t}\" covers \"{u}\" at {size}");
                }
            }
        }
    }
}
