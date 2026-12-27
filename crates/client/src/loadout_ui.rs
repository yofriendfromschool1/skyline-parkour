//! Gear & Gloves: five slots, colourways, level and the sandbox switch. It leaves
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
fn stats(p: Pick, level: u32) -> String {
    let tune = Tuning::default();
    match p {
        Pick::Glove(g) => {
            let (climb, run) = g.power(level);
            format!("WCP {climb:.0}  WRP {run:.0}")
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
            LegGear::Thrusters => "Crouch + Jump".into(),
            LegGear::Phase => format!("{:.0} m, every {:.0} s", tune.blink_range, tune.blink_cd),
            LegGear::Scope => "x2 to x14".into(),
            LegGear::Radio => format!("{} stations", shared::movement::STATIONS),
        },
        Pick::Hip(hip) => match hip {
            HipGear::None => "No extras".into(),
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
                height: px(872),
                padding: UiRect::new(px(60), px(60), px(22), px(12)),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                border: UiRect::bottom(px(3)),
                ..default()
            },
            BorderColor::all(CYAN.with_alpha(0.55)),
            BackgroundColor(Color::srgba(0.012, 0.028, 0.055, 0.972)),
        ))
        .with_children(|root| {
            // Header: title and level.
            root.spawn(Node { width: percent(100), justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::FlexEnd, ..default() }).with_children(|r| {
                r.spawn(Node { flex_direction: FlexDirection::Column, ..default() }).with_children(|r| {
                    r.spawn((Text::new("GEAR & GLOVES"), text(54.0, 700, Color::WHITE)));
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
                    height: px(46),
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
                    r.spawn((Text::new(format!("Sandbox: Unlock All Gear   {}", if on { "ON" } else { "OFF" })), text(23.0, 700, Color::WHITE), Pickable::IGNORE));
                });
                r.spawn((
                    Text::new(if on { "Everything can be equipped. Your real level is untouched" } else { "Click to equip and try everything right now" }),
                    text(19.0, 500, if on { Color::WHITE } else { pale }),
                    Pickable::IGNORE,
                ));
            });

            // Five slots. The gloves are many enough for two columns, the legs few enough
            // to share one.
            root.spawn(Node { width: percent(100), column_gap: px(14), align_items: AlignItems::FlexStart, ..default() }).with_children(|r| {
                let key = |a| format!("   [{}]", settings.binds.short(a));
                let cards = |v: Vec<(Pick, bool, bool)>| v;
                let gloves = cards(Glove::ALL.iter().map(|g| (Pick::Glove(*g), p.has(*g), l.glove == *g)).collect());
                let lefts = cards(LeftGear::ALL.iter().map(|g| (Pick::Left(*g), p.has(*g), l.left == *g)).collect());
                let backs = cards(BackGear::ALL.iter().map(|g| (Pick::Back(*g), p.has(*g), l.back == *g)).collect());
                let legs = cards(LegGear::ALL.iter().map(|g| (Pick::Leg(*g), p.has(*g), l.leg == *g)).collect());
                let hips = cards(HipGear::ALL.iter().map(|g| (Pick::Hip(*g), p.has(*g), l.hip == *g)).collect());
                let columns = [
                    vec![("RIGHT ARM".to_string(), gloves[..9].to_vec())],
                    vec![("GLOVES & TOOLS".to_string(), gloves[9..].to_vec())],
                    vec![(format!("LEFT ARM{}", key(Action::UseLeftArmGear)), lefts)],
                    vec![(format!("BACK{}", key(Action::UseBackGear)), backs)],
                    vec![(format!("RIGHT LEG{}", key(Action::UseRightLeg)), legs), (format!("LEFT LEG{}", key(Action::UseLeftLeg)), hips)],
                ];
                for column in columns {
                    r.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(4), flex_grow: 1.0, flex_basis: px(0), ..default() }).with_children(|r| {
                        for (n, (title, items)) in column.into_iter().enumerate() {
                            r.spawn((Text::new(title), text(20.0, 700, CYAN), Node { margin: UiRect::new(px(0), px(0), px(if n > 0 { 8 } else { 0 }), px(1)), ..default() }));
                            for (pick, have, worn) in items {
                                let (name, hinder, need) = card(pick);
                                let hot = over == Some(pick) && have;
                                r.spawn((
                                    pick,
                                    Hovered(false),
                                    Node {
                                        width: percent(100),
                                        height: px(45),
                                        padding: UiRect::horizontal(px(12)),
                                        align_items: AlignItems::Center,
                                        justify_content: JustifyContent::SpaceBetween,
                                        border: UiRect::left(px(5)),
                                        border_radius: BorderRadius::all(px(4)),
                                        ..default()
                                    },
                                    BorderColor::all(if worn { ORANGE } else { Color::NONE }),
                                    BackgroundColor(if worn { Color::srgba(1.0, 0.45, 0.12, 0.30) } else if hot { Color::srgba(1.0, 1.0, 1.0, 0.17) } else { glass }),
                                ))
                                .with_children(|r| {
                                    let dim = Color::srgba(0.8, 0.86, 0.92, 0.45);
                                    r.spawn((Node { flex_direction: FlexDirection::Column, ..default() }, Pickable::IGNORE)).with_children(|r| {
                                        r.spawn((Text::new(name), text(20.0, 600, if have { Color::WHITE } else { dim }), Pickable::IGNORE));
                                        r.spawn((Text::new(stats(pick, gear_level)), text(14.0, 500, if have { pale } else { dim }), Pickable::IGNORE));
                                    });
                                    r.spawn((Node { flex_direction: FlexDirection::Column, align_items: AlignItems::FlexEnd, ..default() }, Pickable::IGNORE)).with_children(|r| {
                                        let (tag, c) = if have {
                                            (if worn { "ON" } else { "" }.to_string(), Color::srgb(1.0, 0.72, 0.45))
                                        } else {
                                            (format!("lv {need}"), dim)
                                        };
                                        r.spawn((Text::new(tag), text(14.0, 700, c), Pickable::IGNORE));
                                        // What it costs in combo flow.
                                        let cost = if hinder > 0 { format!("-{hinder}%") } else { "0%".into() };
                                        r.spawn((Text::new(cost), text(14.0, 600, if hinder > 0 { Color::srgb(1.0, 0.62, 0.42) } else { Color::srgb(0.45, 0.95, 0.62) }), Pickable::IGNORE));
                                    });
                                });
                            }
                        }
                    });
                }
            });

            // Colourways, light, and what all of it leaves of the flow.
            root.spawn(Node { width: percent(100), justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::FlexEnd, ..default() }).with_children(|r| {
                let swatch = |size: f32| Node {
                    width: px(size),
                    height: px(size),
                    border: UiRect::all(px(3)),
                    border_radius: BorderRadius::all(px(6)),
                    flex_direction: FlexDirection::Column,
                    justify_content: JustifyContent::FlexEnd,
                    overflow: Overflow::clip(),
                    ..default()
                };
                let edge = |pick: Pick, worn: bool| BorderColor::all(if worn { ORANGE } else if over == Some(pick) { Color::WHITE } else { Color::srgba(1.0, 1.0, 1.0, 0.15) });
                for (title, glove) in [("GLOVE COLOURWAY", true), ("GEAR COLOURWAY", false)] {
                    r.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(5), ..default() }).with_children(|r| {
                        r.spawn((Text::new(title), text(18.0, 700, CYAN)));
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
                r.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(5), ..default() }).with_children(|r| {
                    r.spawn((Text::new("ACCENT & LIGHT"), text(18.0, 700, CYAN)));
                    r.spawn(Node { column_gap: px(3), align_items: AlignItems::Center, ..default() }).with_children(|r| {
                        for i in 0..ACCENTS {
                            let c = crate::models::accent(i);
                            r.spawn((Pick::Accent(i), Hovered(false), Node { width: px(21), ..swatch(37.0) }, edge(Pick::Accent(i), l.accent == i), BackgroundColor(Color::linear_rgb(c[0], c[1], c[2]))));
                        }
                        for (pick, on, label) in [(Pick::Glowing, l.glowing, format!("Glow {}", if l.glowing { "On" } else { "Off" })), (Pick::Cycle, l.cycle > 0, format!("Cycle {}", ["Off", "Slow", "Fast", "Wild"][l.cycle as usize % 4]))] {
                            r.spawn((
                                pick,
                                Hovered(false),
                                Node { height: px(37), width: px(104), margin: UiRect::left(px(8)), align_items: AlignItems::Center, justify_content: JustifyContent::Center, border: UiRect::all(px(2)), border_radius: BorderRadius::all(px(5)), ..default() },
                                edge(pick, on),
                                BackgroundColor(if on { ORANGE.with_alpha(0.35) } else { glass }),
                            ))
                            .with_child((Text::new(label), text(16.0, 700, Color::WHITE), Pickable::IGNORE));
                        }
                    });
                });
                r.spawn(Node { flex_direction: FlexDirection::Column, align_items: AlignItems::FlexEnd, ..default() }).with_children(|r| {
                    r.spawn((Text::new(format!("COMBO FLOW UP TO +{}%", l.flow(gear_level))), text(24.0, 700, ORANGE)));
                    r.spawn((Text::new(format!("+{FLOW}% with nothing on, over 50 s of combo")), text(15.0, 500, faint)));
                });
            });

            // What the pointer is on, or what is worn.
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
                    let (name, info) = describe(over.unwrap_or(Pick::Glove(l.glove)), gear_level);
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
    fn everything_fits_above_the_hands() {
        for size in [UVec2::new(1280, 720), UVec2::new(1600, 900), UVec2::new(3440, 1440)] {
            let mut g = Game::sized(size);
            {
                let mut p = g.app.world_mut().resource_mut::<Profile>();
                p.data.sandbox = true;
                p.data.loadout = Loadout { glove: Glove::Adaptive, left: LeftGear::Grappler, back: BackGear::Overdrive, leg: LegGear::Impact, hip: HipGear::Can, ..default() };
            }
            g.tap(KeyCode::Tab);
            g.frames(3);
            let lines: Vec<(String, Rect)> = g.texts().into_iter().map(|t| (t.1, t.2)).collect();
            assert!(lines.len() > 120);
            // Longest numbers next to the tag that says it is on: still one line each.
            for t in ["10.5 to 18.5 m, once", "15 s in, wait 5-26 s", "+55 health, or a hop", "75 m/s or no limit"] {
                let r = lines.iter().find(|l| l.0 == t).unwrap_or_else(|| panic!("no \"{t}\"")).1;
                assert!(r.height() < 22.0 * size.y as f32 / 1080.0, "\"{t}\" wraps at {size}: {r:?}");
            }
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
