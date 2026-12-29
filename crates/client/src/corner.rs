//! The small pill with frame rate and delay, and the switch that clears the screen.

use crate::binds::Action;
use crate::hud::{ChatBox, HudRoot, text};
use crate::menu::{Menu, Page};
use crate::pace::Pace;
use crate::settings::Settings;
use crate::glass;
use crate::ui::PALE;
use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::prelude::*;
use bevy::text::LineBreak;

/// Everything written or drawn over the city is out of sight. Menus still open.
#[derive(Resource, Default)]
pub struct Hidden(pub bool);

/// Things in the city that only point the way: rings, beams, markers.
#[derive(Component)]
pub struct Sign;

#[derive(Component)]
pub struct Pill;

pub fn setup(mut commands: Commands) {
    commands
        .spawn((
            Pill,
            GlobalZIndex(6),
            Node { position_type: PositionType::Absolute, left: px(20), top: px(16), padding: UiRect::axes(px(15), px(6)), border_radius: BorderRadius::all(px(15)), ..default() },
            MaterialNode(glass::HUD),
            Visibility::Hidden,
            Pickable::IGNORE,
        ))
        .with_child((Text::default(), TextLayout { justify: Justify::Left, linebreak: LineBreak::NoWrap }, text(16.0, 600, PALE), Pickable::IGNORE));
}

/// One press clears the screen, another brings everything back.
pub fn toggle(keys: Res<ButtonInput<KeyCode>>, mouse: Res<ButtonInput<MouseButton>>, settings: Res<Settings>, menu: Res<Menu>, chat: Res<ChatBox>, mut hidden: ResMut<Hidden>) {
    if menu.page == Page::Closed && !chat.open && settings.binds.just_pressed(Action::HideUi, &keys, &mouse) {
        hidden.0 = !hidden.0;
    }
}

/// Out of sight with the rest of the display, and while somebody is being dressed: a ring
/// would stand in the middle of the studio.
pub fn signs(hidden: Res<Hidden>, player: Res<crate::player::Player>, mut q: Query<&mut Visibility, With<Sign>>) {
    let want = if hidden.0 || player.showroom.is_some() { Visibility::Hidden } else { Visibility::Inherited };
    for mut v in &mut q {
        v.set_if_neq(want);
    }
}

pub fn pill(settings: Res<Settings>, hidden: Res<Hidden>, diag: Res<DiagnosticsStore>, pace: Option<Res<Pace>>, fg: Option<Res<crate::frame_gen::FgStats>>, time: Res<Time<Real>>, mut q: Query<(&mut Visibility, &Children), (With<Pill>, Without<HudRoot>)>, mut words: Query<&mut Text>, mut next: Local<f32>) {
    let on = settings.visuals.show_fps && !hidden.0;
    let Ok((mut v, kids)) = q.single_mut() else { return };
    v.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden });
    *next -= time.delta_secs();
    // Four times a second: numbers that change with every frame cannot be read.
    if !on || *next > 0.0 {
        return;
    }
    *next = 0.25;
    let ms = diag.get(&FrameTimeDiagnosticsPlugin::FRAME_TIME).and_then(|d| d.smoothed()).unwrap_or(0.0);
    let Ok(mut t) = words.get_mut(kids[0]) else { return };
    let (delay, mouse) = pace.map_or((0.0, None), |p| (p.shown.on_screen, p.shown.mouse));
    let line = match fg.filter(|f| f.active) {
        Some(f) => said_fg(ms, f.base_fps, delay, mouse),
        None => said(ms, delay, mouse),
    };
    if t.0 != line {
        t.0 = line;
    }
}

/// Frames a second, and milliseconds from the hands to the screen: one number for all, or,
/// where the finished picture is turned once more, one for looking round and one for the
/// keys. Before there is a measurement, the time a frame takes, and called so.
fn said(frame: f64, delay: f32, mouse: Option<f32>) -> String {
    let fps = if frame > 0.0 { 1000.0 / frame } else { 0.0 };
    if let Some(m) = mouse.filter(|_| delay > 0.0) {
        return format!("{fps:.0} FPS  |  mouse {m:.1} ms  |  keys {delay:.1} ms");
    }
    if delay > 0.0 { format!("{fps:.0} FPS  |  {delay:.1} ms") } else { format!("{fps:.0} FPS  |  {frame:.1} ms a frame") }
}

/// Honest displayed FPS vs base rendered FPS readout when 2x GPU Frame Generation is active.
fn said_fg(frame: f64, base_fps: f32, delay: f32, mouse: Option<f32>) -> String {
    let fps = if frame > 0.0 { 1000.0 / frame } else { 0.0 };
    let base = if base_fps > 1.0 { base_fps } else { (fps * 0.5) as f32 };
    if let Some(m) = mouse.filter(|_| delay > 0.0) {
        return format!("{fps:.0} FPS ({base:.0} base · 2x FG)  |  mouse {m:.1} ms  |  keys {delay:.1} ms");
    }
    if delay > 0.0 { format!("{fps:.0} FPS ({base:.0} base · 2x FG)  |  {delay:.1} ms") } else { format!("{fps:.0} FPS ({base:.0} base · 2x FG)  |  {frame:.1} ms a frame") }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness::Game;

    #[test]
    fn the_pill_says_both_numbers_and_only_when_asked_for() {
        assert_eq!(said(5.952, 8.4, None), "168 FPS  |  8.4 ms");
        assert_eq!(said(5.952, 0.0, Some(1.0)), "168 FPS  |  6.0 ms a frame");
        assert_eq!(said(5.952, 8.4, Some(1.13)), "168 FPS  |  mouse 1.1 ms  |  keys 8.4 ms");
        assert_eq!(said_fg(4.167, 120.0, 9.2, Some(1.2)), "240 FPS (120 base · 2x FG)  |  mouse 1.2 ms  |  keys 9.2 ms");
        let mut g = Game::playing();
        g.frames(30);
        assert!(!g.sees(" FPS  |  "), "off unless asked for");
        g.app.world_mut().resource_mut::<Settings>().visuals.show_fps = true;
        g.frames(30);
        assert!(g.sees(" FPS  |  "));
    }

    /// A start ring may stand right where somebody opens the loadout.
    #[test]
    fn no_ring_stands_in_the_studio() {
        let mut g = Game::playing();
        g.app.add_systems(Update, signs);
        let ring = g.app.world_mut().spawn((Sign, Visibility::default())).id();
        let shown = |g: &Game| *g.app.world().get::<Visibility>(ring).unwrap() != Visibility::Hidden;
        g.frames(3);
        assert!(shown(&g));
        g.tap(KeyCode::Tab);
        g.frames(10);
        assert!(g.player().showroom.is_some() && !shown(&g));
        g.tap(KeyCode::Tab);
        g.frames(10);
        assert!(g.player().showroom.is_none() && shown(&g));
    }

    #[test]
    fn one_key_clears_the_screen_and_brings_it_back() {
        let mut g = Game::playing();
        g.app.world_mut().resource_mut::<Settings>().visuals.show_fps = true;
        g.app.world_mut().resource_mut::<Settings>().gameplay.telemetry = true;
        g.app.world_mut().resource_mut::<Player>().sim.strike(50.0);
        g.frames(30);
        for key in [KeyCode::F10, KeyCode::KeyH] {
            let before = g.texts().len();
            assert!(before > 20 && g.sees("m/s") && g.sees("FPS") && g.sees("Vel (H / V)") && g.sees("HEALTH"), "{before}");
            g.tap(key);
            g.frames(5);
            assert!(g.texts().is_empty(), "left on the screen: {:?}", g.texts().iter().map(|t| t.1.clone()).collect::<Vec<_>>());
            let marks = |g: &mut Game| g.app.world_mut().query::<(&BackgroundColor, &InheritedVisibility, &ComputedNode)>().iter(g.app.world()).filter(|n| n.1.get() && n.0.0.alpha() > 0.01 && n.2.size.min_element() > 0.0).count();
            assert_eq!(marks(&mut g), 0, "no crosshair, bar or panel either");
            // Escape opens the menu all the same, and closing it leaves the screen clear.
            g.tap(KeyCode::Escape);
            g.frames(5);
            assert!(g.page() == Page::Pause && g.sees("Resume"));
            g.tap(KeyCode::Escape);
            g.frames(5);
            assert!(g.page() == Page::Closed && g.texts().is_empty());
            g.tap(key);
            g.frames(5);
            assert!(g.texts().len() + 3 > before, "all back");
        }
    }

    use crate::player::Player;
}
