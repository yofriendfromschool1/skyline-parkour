//! Heads-up display: speed, flow, move feed, trial clock, chat and
//! labels floating over players and start gates.

use crate::args::Args;
use crate::binds::{Action, Bind, Binds};
use crate::city_view::CityRes;
use crate::pace::Pace;
use crate::player::{Focus, MainCamera, Player};
use crate::icons::{Icon, Icons};
use crate::menu::{Menu, Page};
use crate::missions::Jobs;
use crate::races::Racing;
use crate::school::School;
use crate::profile::Profile;
use crate::rig;
use crate::session::{Screen, Session};
use crate::settings::Settings;
use crate::contest::{Contest, Now};
use crate::trials::{Ghosts, Trials};
pub use crate::ui::{CYAN, ORANGE};
use crate::ui::{AMBER, DIM, FAINT, GREEN, HAIR, ONE_LINE, PALE, REBORN_CRIMSON, REBORN_CYAN, RED, SLATE, chip, fill, groove, micro, panel, rule};
use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::prelude::*;
use bevy::text::{FontWeight, LineBreak};
use shared::loadout::{BackGear, FLOW, Glove, HipGear, Item as _, LeftGear, LegGear};
use shared::movement::*;
use shared::world::CollisionWorld;
use shared::progress::level_of;
use shared::protocol::{MAX_CHAT, format_ms};
use shared::trials::GATE_LIFT;

/// Fonts already on the player's machine; the built-in one is the last resort.
pub fn font() -> FontSource {
    FontSource::List(vec![
        FontSource::Families("Bahnschrift, DIN Alternate, Roboto Condensed, Segoe UI, Helvetica Neue, Noto Sans, Arial".into()),
        FontSource::default(),
    ])
}

pub fn text(size: f32, weight: u16, color: Color) -> impl Bundle {
    (
        TextFont { font: font(), font_size: FontSize::Px(size), weight: FontWeight(weight), ..default() },
        TextColor(color),
    )
}

/// Width of the panel with the speed.
const DIAL: f32 = 304.0;
/// Where the bar under the speed is full, metres a second.
const FAST: f32 = 40.0;

/// Move feed colours: how demanding a technique is.
fn grade_color(g: Grade) -> Color {
    match g {
        Grade::Basic => PALE,
        Grade::Link => Color::srgb(0.45, 0.90, 1.0),
        Grade::Dash => ORANGE,
        Grade::Gear => Color::srgb(0.72, 0.62, 1.0),
    }
}

#[derive(Component)]
pub struct HudRoot;

/// Edges of the view, closing in with a racing heart.
#[derive(Component)]
pub struct Vignette;

pub fn vignette(player: Res<Player>, pulse: Res<crate::audio::Pulse>, time: Res<Time>, mut hurt: Local<f32>, mut q: Query<(&mut BackgroundGradient, &mut Visibility), With<Vignette>>) {
    let used = player.sim.stim_used(&player.tune);
    // How badly hurt, going out slowly as it gets better.
    let bad = if player.sim.state == MoveState::Dead { 1.3 } else { (1.0 - player.sim.health / 100.0).clamp(0.0, 1.0) };
    *hurt += (bad - *hurt) * (1.0 - (-if bad > *hurt { 14.0 } else { 3.0 } * time.delta_secs()).exp());
    for (mut g, mut v) in &mut q {
        let shown = used.is_some() || *hurt > 0.02;
        v.set_if_neq(if shown { Visibility::Inherited } else { Visibility::Hidden });
        if !shown {
            continue;
        }
        let beat = (-pulse.0 * 7.0).exp();
        *g = if let Some(used) = used {
            let c = Color::srgb(0.10, 0.95, 0.75).mix(&Color::srgb(1.0, 0.05, 0.10), (used * 1.15).min(1.0));
            edge_glow(c, 0.10 + 0.14 * used + beat * (0.10 + 0.18 * used))
        } else {
            // A clean crimson edge that breathes, and only the edge: the way ahead stays
            // clear.
            edge_glow(Color::srgb(0.72, 0.01, 0.05), (*hurt * (0.42 + 0.16 * beat)).min(0.75))
        };
    }
}

/// Clear in the middle, black outside a circle as high as the view.
fn scope_edge() -> BackgroundGradient {
    let dark = |a: f32| Color::srgba(0.0, 0.01, 0.02, a);
    RadialGradient::new(UiPosition::CENTER, RadialGradientShape::ClosestSide, vec![ColorStop::percent(dark(0.0), 84.0), ColorStop::percent(dark(0.75), 92.0), ColorStop::percent(dark(1.0), 97.0), ColorStop::percent(dark(1.0), 100.0)]).into()
}

fn edge_glow(c: Color, a: f32) -> BackgroundGradient {
    RadialGradient::new(UiPosition::CENTER, RadialGradientShape::FarthestCorner, vec![ColorStop::percent(c.with_alpha(0.0), 60.0), ColorStop::percent(c.with_alpha(a * 0.30), 82.0), ColorStop::percent(c.with_alpha(a), 100.0)]).into()
}

#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    Speed,
    SpeedBar,
    /// Flow: what it adds, and after how many moves.
    Tier,
    Moves,
    FlowBar,
    /// Everything about flow, which is only there while there is some.
    FlowRow,
    /// Move feed container (shown only while Debug Telemetry `=` is active).
    MoveFeed,
    /// One slot of the move feed, counted from the newest.
    Feed(u8),
    Arrow(u8),
    /// One line of chat, counted from the newest.
    Chat(u8),
    ChatInput,
    /// Distance to the nearest bag still hidden.
    Stash,
    /// Loadout slots: right arm, left arm, back, legs. The key above, the thing below.
    Slot(u8),
    SlotKey(u8),
    SlotName(u8),
    SlotBar(u8),
    /// The groove it is in: gone once it is full again.
    SlotTrack(u8),
    /// How to open Gear & Gloves.
    GearKey,
    Level,
    LevelBar,
    Gains,
    /// Crosshair ticks: a wall to run on the left or right, an edge above.
    Side(u8),
    Edge,
    Lock,
    Dot,
    /// Ring round the crosshair: dash and boost timing.
    Cue,
    /// Telemetry: the panel, a row's value, and the two wallrun arms.
    Telemetry,
    Tele(Tele),
    TeleArm(u8),
    /// Climb boost timing, big, just under the crosshair.
    Boost,
    /// Why something did not happen, or what was just switched.
    Notice,
    /// Something within reach and the key for it, under the crosshair.
    Prompt,
    /// Which vaults are in effect, and the key that changes it.
    Vault,
    /// Round frame and readout of the scope.
    Scope,
    ScopeText,
    Hint,
    /// Compact 5-slot saved position indicator (bottom-left above chat).
    SaveStrip,
    /// Top-center Reborn Afterboost sweet-spot timing bar (`1.15x`).
    AfterboostRoot,
    AfterboostLabel,
    AfterboostSweet,
    AfterboostCursor,
}

/// What the runner's hands could reach just now, for whoever else wants to know.
#[derive(Resource, Default)]
pub struct Sensed(pub Senses);

/// World-projected Reborn grapple target-lock reticle bracket & distance chip (`XX m  [E]`).
#[derive(Component)]
pub struct GrappleLockRoot;

#[derive(Component)]
pub struct GrappleLockBracket;

#[derive(Component)]
pub struct GrappleLockText;

/// Lines of the telemetry panel (Legacy labels; Reborn mode swaps/hides rows cleanly).
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub struct TeleRow(Tele);

#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub struct TeleLabel(Tele);

#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub struct SlotRule(u8);

const REBORN_TIPS: [&str; 6] = [
    "WASD to run, mouse to look, {UpMovement} to jump, vault and climb",
    ("Press {DownMovement} from a stand/jog or {Charge} anytime for a directional Shift Dash burst"),
    "Jump alongside walls or billboards to wallrun; press {UpMovement} to chain wall-to-wall kicks",
    "Grab crimson Swing Bars midair to build momentum and press {UpMovement} to launch across canyons",
    "Press {UseLeftArmGear} to swing/grapple, {UseBackGear} for Aero-Wing, {UseRightLeg} for Mag-Grip, {UseLeftLeg} for Surge",
    "Tap {DownMovement} right before landing to roll, or right before grabbing a Truss to cancel fall damage",
];
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tele {
    Speed,
    Arms,
    Boosts,
    LastBoost,
    LastDash,
    LastRoll,
    Power,
    State,
    Fall,
    Downshift,
    Frame,
    Delay,
}

impl Tele {
    const ROWS: [(Tele, &'static str); 12] = [
        (Tele::Speed, "Vel (H / V)"),
        (Tele::Arms, "Wallruns"),
        (Tele::Boosts, "WCB"),
        (Tele::LastBoost, "Last WCB"),
        (Tele::LastDash, "Last dash"),
        (Tele::LastRoll, "Last roll"),
        (Tele::Power, "WC / WR power"),
        (Tele::State, "State"),
        (Tele::Fall, "Fall risk"),
        (Tele::Downshift, "Downshift"),
        (Tele::Frame, "Frame time"),
        (Tele::Delay, "Input to present"),
    ];
}

fn boost_color(g: BoostGrade) -> Color {
    match g {
        BoostGrade::Crisp => GREEN,
        BoostGrade::Good => AMBER,
        BoostGrade::Fail => RED,
    }
}

fn roll_color(g: RollGrade) -> Color {
    match g {
        RollGrade::Crisp => GREEN,
        RollGrade::Early => AMBER,
        RollGrade::Late => RED,
    }
}

fn risk_color(r: FallRisk) -> Color {
    match r {
        FallRisk::Safe => GREEN,
        FallRisk::Roll => AMBER,
        FallRisk::RollOrDie => ORANGE,
        FallRisk::Deadly => RED,
    }
}

/// Recent moves, newest last, with their age.
#[derive(Resource, Default)]
pub struct Feed {
    moves: Vec<(Trick, f32)>,
    /// The last climb boost and the last refusal, with their age.
    boost: Option<(Boost, f32)>,
    pub denied: Option<(Denied, f32)>,
    /// The last roll out of a fall.
    roll: Option<(RollTime, f32)>,
    /// The vault mode just switched to, and the last wallrun dash, with their age.
    vault: Option<(VaultMode, f32)>,
    dash: Option<(Dash, f32)>,
    /// Something the gear just did, in words.
    pub note: Option<(String, Color, f32)>,
    /// How long ago a vault filled the wings again.
    pub refill: Option<f32>,
    /// Auto-hiding top-center Saved Positions toast (`> 0.0` visible, `0.0` completely hidden).
    pub save_timer: f32,
    pub save_note: Option<(String, Color)>,
}

impl Feed {
    pub fn ping_save(&mut self, msg: impl Into<String>, color: Color) {
        self.save_timer = 2.5;
        self.save_note = Some((msg.into(), color));
    }
}

/// From a warm start through white heat to cold blue at the very top.
fn flow_color(percent: f32) -> Color {
    let k = (percent / FLOW as f32).clamp(0.0, 1.0);
    if k < 0.5 { ORANGE.mix(&AMBER, k * 2.0) } else { AMBER.mix(&CYAN, (k - 0.5) * 2.0) }
}

fn vault_color(m: VaultMode) -> Color {
    if m == VaultMode::Speed { ORANGE } else { CYAN }
}

/// One-line lessons, each gone for good once the move has been done.
/// `{X}` is replaced by the key bound to action X.
const TIPS: [(&str, &[Trick]); 16] = [
    ("WASD to run, mouse to look, {UpMovement} to jump", &[]),
    ("Press {UpMovement} right at the edge of a roof: it nearly doubles your speed", &[Trick::EdgeJump]),
    ("{Charge}, then {UpMovement} at a roof edge: long jump. Charge lasts half a second", &[Trick::LongJump]),
    ("Away from an edge, {Charge} + {UpMovement} is a high jump", &[Trick::HighJump]),
    ("Press {UpMovement} at a low wall to vault it. Hold it to be thrown high off the top", &[Trick::MonkeyHop]),
    ("Press {VaultSwap} for speed vaults: low, they keep all your speed and turn it where you look", &[Trick::SpeedVault, Trick::DropdownDash, Trick::CoilVaultDash]),
    ("Hold {UpMovement} against a wall to climb it", &[Trick::WallClimb, Trick::Ledge]),
    ("The moment you grab a wall, flick away, look up and tap {UpMovement}: climb boost. Faster is higher", &[Trick::Wcb, Trick::DoubleWcb]),
    ("Jump along a wall and keep {UpMovement} held to wallrun. Press it again to kick off", &[Trick::Wallrun]),
    ("Tap {DownMovement} a tenth of a second before a hard landing to roll. Too early, and it hurts", &[Trick::Roll]),
    ("In midair with a wall behind you, {Charge} + {UpMovement} kicks off it. No WASD goes straight up", &[Trick::Slj]),
    ("Tap {DownMovement} in midair to coil your legs over an edge", &[Trick::Coil]),
    ("Press {UpMovement} right after catching a wall: wallrun dash. Out of a charged jump or a downshift it is much faster", &[Trick::ChargedDash, Trick::DownshiftDash, Trick::WallrunDash, Trick::DoubleWallrunDash, Trick::CoilDash, Trick::DropDash]),
    ("Near a roof edge, press {DownMovement} to drop down the wall and land softer. Keep it held to hang on", &[Trick::Dropdown]),
    ("Hold {Crouch} in midair to dive, at any speed. With {Charge} first it is a downshift", &[Trick::Downshift]),
    ("In midair, {Charge} then {Crouch} slams you down at full speed. Tap {DownMovement} right before the ground to roll into a slide", &[Trick::Downshift, Trick::Downslam]),
];

/// Fill in the player's own keys.
fn with_keys(text: &str, binds: &Binds) -> String {
    let mut out = text.to_string();
    for a in Action::ALL {
        let mark = format!("{{{}}}", a.id());
        if out.contains(&mark) {
            out = out.replace(&mark, binds.short(*a));
        }
    }
    out
}

#[derive(Resource, Default)]
pub struct Tips {
    done: [bool; TIPS.len()],
    age: f32,
}

impl Tips {
    /// No lessons, for spectating and captures.
    pub fn silence(&mut self) {
        self.done = [true; TIPS.len()];
    }

    fn update(&mut self, events: &[MoveEvent], dt: f32) -> &'static str {
        for e in events {
            for (i, (_, tricks)) in TIPS.iter().enumerate() {
                let hit = match e {
                    MoveEvent::Jump => i == 0,
                    MoveEvent::Trick(t) => tricks.contains(t),
                    _ => false,
                };
                if hit && !self.done[i] {
                    self.done[i] = true;
                    self.age = 0.0;
                }
            }
        }
        self.age += dt;
        let Some(i) = self.done.iter().position(|d| !d) else { return "" };
        // Nobody wants to be nagged: move on after a while.
        if self.age > 25.0 {
            self.done[i] = true;
            self.age = 0.0;
        }
        if self.age > 1.2 { TIPS[i].0 } else { "" }
    }
}

#[derive(Resource, Default)]
pub struct ChatBox {
    pub open: bool,
    pub text: String,
}

/// The key for a door at hand, pinned to the door.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum DoorPrompt {
    Whole,
    Key,
    Does,
}

/// Pool of labels pinned to world positions.
#[derive(Component)]
pub struct WorldLabel(usize);
const LABELS: usize = 40;
const CHAT_ROWS: u8 = 9;
const FEED: u8 = 6;

fn abs() -> Node {
    Node { position_type: PositionType::Absolute, ..default() }
}

/// Icons of the five places for gear, in the order of the slots.
pub const SLOTS: [Icon; 5] = [Icon::Glove, Icon::Hook, Icon::Wing, Icon::Boot, Icon::Flask];

/// Bright while something is worn there.
#[derive(Component)]
pub struct SlotIcon(u8);

pub fn slot_icons(player: Res<Player>, city: Res<CityRes>, mut q: Query<(&SlotIcon, &mut ImageNode)>) {
    let reborn = city.city.mode == shared::GameMode::Reborn;
    let l = &player.loadout;
    let rl = &player.sim.reborn_loadout;
    let worn = if reborn {
        [true, true, rl.cable == shared::loadout::RebornCable::CableGlider, rl.binoculars || rl.surge, false]
    } else {
        [true, l.left != LeftGear::None, l.back != BackGear::None, l.leg != LegGear::None, l.hip != HipGear::None]
    };
    for (s, mut i) in &mut q {
        let c = if worn[s.0 as usize % 5] { PALE } else { PALE.with_alpha(0.22) };
        if i.color != c {
            i.color = c;
        }
    }
}

/// Toggle Legacy vs Reborn HUD structure cleanly (4 Reborn gear slots, Reborn telemetry rows).
pub fn mode_sync(
    city: Res<CityRes>,
    mut rows: Query<(&TeleRow, &mut Node), Without<SlotRule>>,
    mut labels: Query<(&TeleLabel, &mut Text)>,
    mut rules: Query<(&SlotRule, &mut Node), Without<TeleRow>>,
) {
    let reborn = city.city.mode == shared::GameMode::Reborn;
    for (r, mut n) in &mut rules {
        let want = if reborn && r.0 == 4 { Display::None } else { Display::Flex };
        if n.display != want {
            n.display = want;
        }
    }
    for (row, mut n) in &mut rows {
        let hidden = reborn && matches!(row.0, Tele::Arms | Tele::Power | Tele::Downshift);
        let want = if hidden { Display::None } else { Display::Flex };
        if n.display != want {
            n.display = want;
        }
    }
    for (lbl, mut t) in &mut labels {
        let want = if reborn {
            match lbl.0 {
                Tele::Speed => "Vel (H / V)",
                Tele::Boosts => "Flow",
                Tele::LastBoost => "Shift Dash",
                Tele::LastDash => "Primary [E]",
                Tele::LastRoll => "Surge",
                Tele::State => "State",
                Tele::Fall => "Fall risk",
                Tele::Frame => "Frame time",
                Tele::Delay => "Input to present",
                Tele::Arms | Tele::Power | Tele::Downshift => "",
            }
        } else {
            Tele::ROWS.iter().find(|r| r.0 == lbl.0).map_or("", |r| r.1)
        };
        if t.0 != want {
            t.0 = want.into();
        }
    }
}

pub fn setup(mut commands: Commands, icons: Res<Icons>) {
    commands
        .spawn((HudRoot, Node { width: percent(100), height: percent(100), ..abs() }, Visibility::Hidden, Pickable::IGNORE))
        .with_children(|p| {
            p.spawn((Vignette, Node { width: percent(100), height: percent(100), ..abs() }, edge_glow(Color::NONE, 0.0), Visibility::Hidden, Pickable::IGNORE));
            for i in 0..LABELS {
                p.spawn((
                    WorldLabel(i),
                    Node { padding: UiRect::axes(px(11), px(4)), left: px(0), top: px(0), border: UiRect::all(px(1)), border_radius: BorderRadius::all(px(7)), ..abs() },
                    Text::default(),
                    TextLayout::new(Justify::Center, LineBreak::NoWrap),
                    text(17.0, 600, PALE),
                    BackgroundColor(SLATE),
                    BorderColor::all(HAIR),
                    Visibility::Hidden,
                ));
            }
            // A door at hand: crisp door icon badge, key cap, and Open/Close action.
            p.spawn((
                DoorPrompt::Whole,
                Node { padding: UiRect::axes(px(10), px(6)), column_gap: px(8), left: px(0), top: px(0), align_items: AlignItems::Center, border: UiRect::all(px(1.5)), border_radius: BorderRadius::all(px(8)), ..abs() },
                BackgroundColor(SLATE),
                BorderColor::all(CYAN.with_alpha(0.65)),
                Visibility::Hidden,
            ))
            .with_children(|p| {
                // Miniature geometric door icon (framed portal + handle dot).
                p.spawn((
                    Node { width: px(15), height: px(21), border: UiRect::all(px(1.5)), border_radius: BorderRadius::top(px(2)), align_items: AlignItems::Center, justify_content: JustifyContent::FlexEnd, padding: UiRect::right(px(2)), ..default() },
                    BorderColor::all(CYAN.with_alpha(0.90)),
                ))
                .with_child((
                    Node { width: px(3), height: px(3), border_radius: BorderRadius::MAX, ..default() },
                    BackgroundColor(CYAN),
                ));
                p.spawn((Node { min_width: px(25), height: px(25), padding: UiRect::horizontal(px(6)), align_items: AlignItems::Center, justify_content: JustifyContent::Center, border: UiRect::all(px(1.5)), border_radius: BorderRadius::all(px(5)), ..default() }, BorderColor::all(PALE.with_alpha(0.85))))
                    .with_child((DoorPrompt::Key, Text::default(), ONE_LINE, text(15.0, 700, PALE)));
                p.spawn((DoorPrompt::Does, Text::default(), ONE_LINE, text(17.0, 600, PALE), Node { margin: UiRect::right(px(4)), ..default() }));
            });
            // Crosshair.
            p.spawn(Node { width: percent(100), height: percent(100), align_items: AlignItems::Center, justify_content: JustifyContent::Center, ..abs() })
                .with_children(|p| {
                    p.spawn((
                        Item::Dot,
                        Node { width: px(5), height: px(5), border_radius: BorderRadius::MAX, ..default() },
                        BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.8)),
                    ));
                    for (i, x) in [-34.0, 34.0].into_iter().enumerate() {
                        p.spawn((Item::Side(i as u8), Node { width: px(3), height: px(22), margin: UiRect::left(px(x * 2.0)), border_radius: BorderRadius::MAX, ..abs() }, BackgroundColor(Color::NONE)));
                    }
                    p.spawn((Item::Edge, Node { width: px(22), height: px(3), margin: UiRect::bottom(px(68)), border_radius: BorderRadius::MAX, ..abs() }, BackgroundColor(Color::NONE)));
                    p.spawn((Item::Lock, Node { width: px(34), height: px(34), border: UiRect::all(px(2)), border_radius: BorderRadius::all(px(8)), ..abs() }, BorderColor::all(Color::NONE)));
                    p.spawn((Item::Cue, Node { border: UiRect::all(px(3)), border_radius: BorderRadius::MAX, ..abs() }, BorderColor::all(Color::NONE)));
                });
            // World-projected Reborn grapple target-lock reticle bracket + distance readout.
            p.spawn((
                GrappleLockRoot,
                Node {
                    position_type: PositionType::Absolute,
                    left: px(0),
                    top: px(0),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: px(4),
                    ..default()
                },
                Visibility::Hidden,
                Pickable::IGNORE,
            ))
            .with_children(|r| {
                r.spawn((
                    GrappleLockBracket,
                    Node {
                        width: px(32),
                        height: px(32),
                        border: UiRect::all(px(2.5)),
                        border_radius: BorderRadius::all(px(4)),
                        ..default()
                    },
                    BorderColor::all(CYAN),
                    BackgroundColor(Color::srgba(0.06, 0.85, 1.0, 0.12)),
                    Pickable::IGNORE,
                ));
                r.spawn((
                    Node {
                        padding: UiRect::axes(px(7), px(2)),
                        border_radius: BorderRadius::all(px(4)),
                        ..default()
                    },
                    BackgroundColor(SLATE),
                    Pickable::IGNORE,
                ))
                .with_child((GrappleLockText, Text::default(), ONE_LINE, text(12.5, 700, CYAN), Pickable::IGNORE));
            });
            // Move feed: compact translucent strip in the bottom-left, debug telemetry only.
            p.spawn((
                Item::MoveFeed,
                Node { left: px(28), bottom: px(22), justify_content: JustifyContent::FlexStart, align_items: AlignItems::Center, column_gap: px(4), ..abs() },
                Visibility::Hidden,
            ))
            .with_children(|p| {
                for i in (0..FEED).rev() {
                    p.spawn((Item::Feed(i), Text::default(), ONE_LINE, text(16.0, 600, PALE), chip(7.0, 2.0)));
                    if i > 0 {
                        p.spawn((Item::Arrow(i), Text::default(), ONE_LINE, text(16.0, 600, DIM), chip(1.5, 2.0)));
                    }
                }
            });
            // The scope: dark round the edge, a fine cross, and how far things are.
            p.spawn((Item::Scope, Node { width: percent(100), height: percent(100), align_items: AlignItems::Center, justify_content: JustifyContent::Center, ..abs() }, scope_edge(), Visibility::Hidden, Pickable::IGNORE)).with_children(|p| {
                for (w, h) in [(px(150), px(1)), (px(1), px(150))] {
                    p.spawn((Node { width: w, height: h, ..abs() }, BackgroundColor(CYAN.with_alpha(0.55))));
                }
                p.spawn((Item::ScopeText, Text::default(), ONE_LINE, text(22.0, 600, CYAN), Node { margin: UiRect::top(px(560)), padding: UiRect::axes(px(14), px(4)), border_radius: BorderRadius::all(px(7)), ..abs() }, BackgroundColor(SLATE)));
            });
            // What is within reach right now.
            p.spawn(Node { width: percent(100), top: percent(53.5), justify_content: JustifyContent::Center, ..abs() }).with_child((
                Item::Prompt,
                Text::default(), ONE_LINE,
                text(20.0, 600, CYAN),
                chip(14.0, 5.0),
            ));
            // Timing of the last climb boost, where the eyes already are.
            p.spawn(Node { width: percent(100), top: percent(57), flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: px(2), ..abs() }).with_children(|p| {
                p.spawn((Item::Boost, Text::default(), ONE_LINE, text(33.0, 600, PALE), chip(16.0, 3.0)));
                p.spawn((Item::Notice, Text::default(), ONE_LINE, text(18.0, 500, DIM), chip(14.0, 4.0)));
            });
            let (node, glass) = panel(18.0, 14.0, 4.0);
            p.spawn((Item::Telemetry, Node { position_type: PositionType::Absolute, right: px(48), bottom: px(272), width: px(344), ..node }, glass, Visibility::Hidden))
            .with_children(|p| {
                for (row, label) in Tele::ROWS {
                    p.spawn((TeleRow(row), Node { justify_content: JustifyContent::SpaceBetween, column_gap: px(16), ..default() })).with_children(|p| {
                        p.spawn((TeleLabel(row), Text::new(label), text(16.0, 500, FAINT)));
                        if row == Tele::Arms {
                            p.spawn(Node { column_gap: px(8), ..default() }).with_children(|p| {
                                for i in 0..2 {
                                    p.spawn((Item::TeleArm(i), Text::new(["[L]", "[R]"][i as usize]), text(16.0, 600, PALE)));
                                }
                            });
                        } else {
                            p.spawn((Item::Tele(row), Text::default(), ONE_LINE, text(16.0, 600, PALE)));
                        }
                    });
                }
            });
            p.spawn(Node { width: percent(100), bottom: percent(30), justify_content: JustifyContent::Center, ..abs() })
                .with_child((
                    Item::Hint,
                    Text::default(), ONE_LINE,
                    text(21.0, 500, PALE),
                    chip(20.0, 10.0),
                ));
            crate::gauges::spawn(p);
            // Speed, what is next to vault, and flow.
            let (node, glass) = panel(24.0, 15.0, 8.0);
            p.spawn((Node { position_type: PositionType::Absolute, right: px(48), bottom: px(40), width: px(DIAL), ..node }, glass)).with_children(|p| {
                let row = || Node { width: percent(100), justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Baseline, ..default() };
                p.spawn(row()).with_children(|p| {
                    p.spawn((Item::Speed, Text::default(), ONE_LINE, text(70.0, 700, PALE)));
                    p.spawn((Text::new("m/s"), text(20.0, 600, FAINT)));
                });
                p.spawn(groove(5.0)).with_children(|p| {
                    p.spawn((Item::SpeedBar, fill(PALE)));
                    // A mark at every ten.
                    for k in 1..4 {
                        p.spawn((Node { left: percent(k as f32 * 10.0 / FAST * 100.0), width: px(2), height: percent(100), ..abs() }, BackgroundColor(Color::srgba(0.02, 0.03, 0.04, 0.8))));
                    }
                });
                p.spawn((Item::FlowRow, Node { flex_direction: FlexDirection::Column, row_gap: px(8), padding: UiRect::top(px(2)), display: Display::None, ..default() })).with_children(|p| {
                    p.spawn(row()).with_children(|p| {
                        p.spawn((Item::Tier, Text::default(), ONE_LINE, text(18.0, 600, ORANGE)));
                        p.spawn((Item::Moves, Text::default(), ONE_LINE, text(16.0, 500, FAINT)));
                    });
                    p.spawn(groove(5.0)).with_child((Item::FlowBar, fill(ORANGE)));
                });
                p.spawn(Node { height: px(1), ..default() });
                p.spawn(rule(false));
                p.spawn((Item::Vault, Text::default(), ONE_LINE, text(16.0, 600, CYAN), chip(8.0, 3.0)));
            });
            // Loadout: five slots with their keys and charge, and under them the level.
            p.spawn(Node { right: px(48), top: px(32), flex_direction: FlexDirection::Column, align_items: AlignItems::FlexEnd, row_gap: px(8), ..abs() }).with_children(|p| {
                let (node, glass) = panel(10.0, 10.0, 9.0);
                p.spawn((node, glass)).with_children(|p| {
                    p.spawn(Node { column_gap: px(4), ..default() }).with_children(|p| {
                        for i in 0..5 {
                            if i > 0 {
                                p.spawn((SlotRule(i), rule(true)));
                            }
                            p.spawn((Item::Slot(i), Node { min_width: px(100), padding: UiRect::axes(px(8), px(5)), flex_direction: FlexDirection::Column, row_gap: px(2), border_radius: BorderRadius::all(px(6)), ..default() }, BackgroundColor(Color::NONE))).with_children(|p| {
                                p.spawn(Node { column_gap: px(8), align_items: AlignItems::Center, ..default() }).with_children(|p| {
                                    p.spawn((SlotIcon(i), icons.at(SLOTS[i as usize], 25.0, FAINT)));
                                    p.spawn(Node { flex_direction: FlexDirection::Column, ..default() }).with_children(|p| {
                                        p.spawn((Item::SlotKey(i), Text::default(), micro(12.0, CYAN)));
                                        p.spawn((Item::SlotName(i), Text::default(), ONE_LINE, text(16.0, 600, PALE)));
                                    });
                                });
                                p.spawn((Item::SlotTrack(i), Node { margin: UiRect::top(px(4)), ..groove(3.0).0 }, groove(3.0).1, Visibility::Hidden)).with_child((Item::SlotBar(i), fill(CYAN)));
                            });
                        }
                    });
                    p.spawn(rule(false));
                    p.spawn(Node { width: percent(100), padding: UiRect::horizontal(px(10)), column_gap: px(14), align_items: AlignItems::Center, ..default() }).with_children(|p| {
                        p.spawn((Item::Level, Text::default(), ONE_LINE, text(15.0, 600, DIM)));
                        let (node, back) = groove(4.0);
                        p.spawn((Node { flex_grow: 1.0, width: Val::Auto, ..node }, back)).with_child((Item::LevelBar, fill(ORANGE)));
                        p.spawn((Item::GearKey, Text::default(), ONE_LINE, text(15.0, 500, FAINT)));
                    });
                });
                p.spawn((Item::Stash, Text::default(), ONE_LINE, text(17.0, 600, PALE), chip(12.0, 5.0)));
                p.spawn((Item::Gains, Text::default(), TextLayout::new(Justify::Right, LineBreak::NoWrap), text(18.0, 600, ORANGE), chip(12.0, 5.0)));
            });
            // Auto-hiding top-center Saved Positions pill (100% invisible unless saving/loading/cycling/rejected).
            p.spawn(Node { width: percent(100), top: px(16), justify_content: JustifyContent::Center, ..abs() })
                .with_child((
                    Item::SaveStrip,
                    Text::default(),
                    ONE_LINE,
                    text(14.5, 600, PALE),
                    chip(14.0, 5.0),
                    Visibility::Hidden,
                ));
            // Top-center Reborn Afterboost Sweet-Spot Timing Bar (1.15x speed boost!).
            p.spawn((
                Item::AfterboostRoot,
                Node {
                    width: percent(100),
                    top: px(78),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: px(5),
                    ..abs()
                },
                Visibility::Hidden,
                Pickable::IGNORE,
            ))
            .with_children(|ab| {
                ab.spawn((
                    Node {
                        width: px(328),
                        padding: UiRect::axes(px(14), px(9)),
                        flex_direction: FlexDirection::Column,
                        row_gap: px(6),
                        border: UiRect::all(px(1.5)),
                        border_radius: BorderRadius::all(px(5)),
                        ..default()
                    },
                    BackgroundColor(SLATE),
                    BorderColor::all(REBORN_CYAN.with_alpha(0.55)),
                ))
                .with_children(|box_| {
                    box_.spawn((
                        Item::AfterboostLabel,
                        Text::new("AFTERBOOST  [SPACE]"),
                        micro(12.0, REBORN_CYAN),
                    ));
                    box_.spawn((
                        Node {
                            width: percent(100),
                            height: px(14),
                            border_radius: BorderRadius::all(px(3)),
                            overflow: Overflow::clip(),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.08, 0.11, 0.16, 0.92)),
                    ))
                    .with_children(|track| {
                        track.spawn((
                            Item::AfterboostSweet,
                            Node {
                                position_type: PositionType::Absolute,
                                left: percent(30.0),
                                width: percent(36.0),
                                height: percent(100),
                                ..default()
                            },
                            BackgroundColor(REBORN_CYAN.with_alpha(0.55)),
                        ));
                        track.spawn((
                            Item::AfterboostCursor,
                            Node {
                                position_type: PositionType::Absolute,
                                left: percent(48.0),
                                width: px(5),
                                height: percent(100),
                                border_radius: BorderRadius::all(px(2)),
                                ..default()
                            },
                            BackgroundColor(Color::WHITE),
                        ));
                    });
                });
            });
            // Chat.
            p.spawn(Node { left: px(28), bottom: px(62), width: px(620), flex_direction: FlexDirection::Column, align_items: AlignItems::FlexStart, row_gap: px(4), ..abs() }).with_children(|p| {
                for i in (0..CHAT_ROWS).rev() {
                    p.spawn((Item::Chat(i), Text::default(), ONE_LINE, text(18.0, 500, PALE), chip(11.0, 3.0)));
                }
                p.spawn((
                    Item::ChatInput,
                    Node { padding: UiRect::axes(px(14), px(8)), border: UiRect::all(px(1)), border_radius: BorderRadius::all(px(7)), ..default() },
                    BackgroundColor(SLATE),
                    BorderColor::all(HAIR),
                    Visibility::Hidden,
                ))
                .with_child((Text::default(), text(20.0, 500, PALE)));
            });
        });
}

/// Keep the layout the same size on every resolution.
pub fn scale(windows: Query<&Window>, mut ui: ResMut<UiScale>) {
    if let Ok(w) = windows.single() {
        let s = (w.height() / 1080.0).clamp(0.45, 3.0);
        if (ui.0 - s).abs() > 0.005 {
            ui.0 = s;
        }
    }
}

pub fn visibility(screen: Res<State<Screen>>, menu: Res<Menu>, args: Res<Args>, hidden: Res<crate::corner::Hidden>, mut q: Query<&mut Visibility, With<HudRoot>>) {
    for mut v in &mut q {
        v.set_if_neq(if *screen.get() == Screen::Playing && menu.page == Page::Closed && args.views.is_empty() && !hidden.0 { Visibility::Inherited } else { Visibility::Hidden });
    }
}

pub fn chat_input(mut chat: ResMut<ChatBox>, mut keys: MessageReader<KeyboardInput>, mut session: ResMut<Session>, focus: Res<Focus>, settings: Res<Settings>) {
    for k in keys.read() {
        if k.state != ButtonState::Pressed {
            continue;
        }
        if !chat.open {
            if focus.game && !k.repeat && (k.key_code == KeyCode::Enter || settings.binds.get(Action::Chat).contains(&Bind::Key(k.key_code))) {
                chat.open = true;
                chat.text.clear();
            }
            continue;
        }
        match &k.logical_key {
            Key::Enter => {
                if let Some(net) = &mut session.net {
                    net.chat(&chat.text);
                }
                chat.open = false;
            }
            Key::Escape => chat.open = false,
            Key::Backspace => {
                chat.text.pop();
            }
            _ => {
                if let Some(t) = &k.text
                    && chat.text.chars().count() < MAX_CHAT
                {
                    chat.text.extend(t.chars().filter(|c| !c.is_control()));
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update(
    player: Res<Player>,
    (trials, contest): (Res<Trials>, Res<Contest>),
    session: Res<Session>,
    city: Res<CityRes>,
    chat: Res<ChatBox>,
    mut feed: ResMut<Feed>,
    mut items: Query<(&Item, Option<&mut Text>, Option<&mut Node>, Option<&mut BackgroundColor>, Option<&mut TextColor>, Option<&mut Visibility>, Option<&mut BorderColor>, Option<&Children>), (Without<ChildOfInput>, Without<TeleRow>, Without<TeleLabel>, Without<SlotRule>)>,
    mut inner: Query<&mut Text, (Without<Item>, Without<TeleLabel>)>,
    time: Res<Time>,
    mut shown: Local<f32>,
    mut tips: ResMut<Tips>,
    (settings, profile, stash): (Res<Settings>, Res<Profile>, Res<crate::stash::Nearest>),
    (pace, diag, mut sensed, args): (Option<Res<Pace>>, Res<DiagnosticsStore>, ResMut<Sensed>, Res<Args>),
) {
    let dt = time.delta_secs();
    let p = &player.sim;
    let world = &city.world;
    let mut near = p.senses(world, &city.city.features, &player.tune);
    if city.city.is_lava_map {
        // Gear is stowed up the lava tower: no lock-on, nothing to attach to, nothing to
        // promise that the key would not do.
        (near.target, near.grip, near.anchor, near.lock_point, near.line) = (None, false, None, None, false);
    }
    sensed.0 = near;
    let tip = if player.bot.is_none() { tips.update(&player.events, dt) } else { "" };
    let feed = &mut *feed;
    for f in &mut feed.moves {
        f.1 += dt;
    }
    if let Some(b) = &mut feed.boost {
        b.1 += dt;
    }
    if let Some(r) = &mut feed.roll {
        r.1 += dt;
    }
    if let Some(d) = &mut feed.denied {
        d.1 += dt;
    }
    if let Some(v) = &mut feed.vault {
        v.1 += dt;
    }
    if let Some(d) = &mut feed.dash {
        d.1 += dt;
    }
    if let Some(n) = &mut feed.note {
        n.2 += dt;
    }
    if feed.save_timer > 0.0 {
        feed.save_timer = (feed.save_timer - dt).max(0.0);
        if feed.save_timer <= 0.0 {
            feed.save_note = None;
        }
    }
    if let Some(d) = p.last_dash.filter(|d| feed.dash.is_none_or(|f| f.0 != *d)) {
        feed.dash = Some((d, 0.0));
    }
    for e in &player.events {
        if *e == MoveEvent::Trick(Trick::WingVault) {
            feed.refill = Some(0.0);
        }
        match e {
            MoveEvent::Trick(t) => feed.moves.push((*t, 0.0)),
            MoveEvent::Boost(b) => feed.boost = Some((*b, 0.0)),
            MoveEvent::Rolled(t) => feed.roll = Some((*t, 0.0)),
            MoveEvent::Denied(d) => feed.denied = Some((*d, 0.0)),
            MoveEvent::VaultMode(m) => feed.vault = Some((*m, 0.0)),
            MoveEvent::Powergrip(on) => feed.note = Some(if *on { ("POWERGRIP ON: look up or down to climb".into(), GREEN, 0.0) } else { ("POWERGRIP OFF".into(), PALE, 0.0) }),
            MoveEvent::StimIn => feed.note = Some(("STIM IN: pull it before it runs out".into(), GREEN, 0.0)),
            MoveEvent::StimOut(w) => feed.note = Some((format!("STIM OUT: ready again in {w:.0} s"), if *w < 10.0 { GREEN } else { AMBER }, 0.0)),
            MoveEvent::Overdose => feed.note = Some(("OVERDOSE".into(), RED, 0.0)),
            MoveEvent::AutoPhase(on) => feed.note = Some((format!("PROP PHASING {}", if *on { "ON" } else { "OFF" }), if *on { GREEN } else { AMBER }, 0.0)),
            MoveEvent::DeckArmed(on) => feed.note = Some((if *on { "DECK READY: the next landing rolls on" } else { "DECK PUT AWAY" }.into(), if *on { GREEN } else { AMBER }, 0.0)),
            MoveEvent::Uncapped(on) => feed.note = Some((if *on { "SPEED UNCAPPED" } else { "SPEED CAP 75 m/s" }.into(), if *on { ORANGE } else { CYAN }, 0.0)),
            MoveEvent::LinePole(_) => feed.note = Some((format!("POLE SET: go to the other end and press {}", settings.binds.short(Action::UseBackGear)), GREEN, 0.0)),
            MoveEvent::LineBack(_) => feed.note = Some(("CABLE TAKEN BACK".into(), CYAN, 0.0)),
            MoveEvent::Radio(n) => feed.note = Some((if *n > 0 { format!("NOW PLAYING: {}", crate::audio::STATION[*n as usize - 1]) } else { "RADIO OFF".into() }, CYAN, 0.0)),
            MoveEvent::TrussCatch => feed.note = Some(("TRUSS CATCH".into(), GREEN, 0.0)),
            MoveEvent::RebornMagGrip(on) => feed.note = Some((if *on { "MAG-GRIP ON" } else { "MAG-GRIP OFF" }.into(), CYAN, 0.0)),
            MoveEvent::RebornSurge => feed.note = Some(("ADRENALINE SURGE".into(), GREEN, 0.0)),
            MoveEvent::LeverPulled { .. } => feed.note = Some(("BLAST GATE OPENED".into(), GREEN, 0.0)),
            MoveEvent::PoolSplash(_) => feed.note = Some(("POOL SAVE".into(), CYAN, 0.0)),
            _ => {}
        }
    }
    if p.flow.chain == 0 && feed.moves.last().is_some_and(|f| f.1 > 2.2) {
        feed.moves.clear();
    }
    let extra = feed.moves.len().saturating_sub(FEED as usize);
    feed.moves.drain(..extra);
    let telemetry = settings.gameplay.telemetry;
    let risk = telemetry.then(|| p.fall_risk(world, &player.tune)).flatten();

    // The number is smoothed a touch so it can be read at a glance.
    let speed = p.vel.length();
    *shown = if (speed - *shown).abs() < 0.01 { speed } else { *shown + (speed - *shown) * (1.0 - (-14.0 * dt).exp()) };
    let fade = |age: f32, hold: f32| (1.0 - (age - hold) / 0.8).clamp(0.0, 1.0);

    let reborn = city.city.mode == shared::GameMode::Reborn;
    let slots = slot_shares(&player, reborn);
    if let Some(r) = &mut feed.refill {
        *r += dt;
    }
    for (item, text, node, bg, color, vis, border, kids) in &mut items {
        let set = |t: Option<Mut<Text>>, s: String| {
            if let Some(mut t) = t
                && t.0 != s
            {
                t.0 = s;
            }
        };
        // Bars glide to where they belong.
        let width = |n: Option<Mut<Node>>, k: f32| {
            if let Some(mut n) = n {
                let (now, want) = (if let Val::Percent(v) = n.width { v } else { 0.0 }, k.clamp(0.0, 1.0) * 100.0);
                let next = if (want - now).abs() < 0.4 { want } else { now + (want - now) * (1.0 - (-18.0 * time.delta_secs()).exp()) };
                if next != now {
                    n.width = percent(next);
                }
            }
        };
        let show = |v: Option<Mut<Visibility>>, on: bool| {
            if let Some(mut v) = v {
                v.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden });
            }
        };
        let paint = |c: Option<Mut<TextColor>>, k: Color| {
            if let Some(mut c) = c {
                c.set_if_neq(TextColor(k));
            }
        };
        // Bright facades are right behind this text; it needs something to sit on.
        let back = |b: Option<Mut<BackgroundColor>>, k: f32| {
            if let Some(mut b) = b {
                b.set_if_neq(BackgroundColor(SLATE.with_alpha(SLATE.alpha() * k.clamp(0.0, 1.0))));
            }
        };
        match item {
            Item::Speed => {
                set(text, format!("{:.1}", *shown));
                let k = ((*shown - 9.0) / 11.0).clamp(0.0, 1.0);
                paint(color, PALE.mix(&ORANGE, k));
            }
            Item::Tier => {
                if reborn {
                    let rf = p.reborn_flow();
                    set(text, format!("MOMENTUM  {:.0}%", rf * 100.0));
                    paint(color, REBORN_CYAN.mix(&REBORN_CRIMSON, rf));
                    continue;
                }
                let f = &p.flow;
                set(text, format!("FLOW  +{:.0}%", f.percent()));
                paint(color, if f.chain > 0 { flow_color(f.percent()) } else { FAINT });
            }
            Item::Moves => set(text, match p.flow.chain {
                0 => String::new(),
                1 => "1 move".into(),
                n => format!("{n} moves"),
            }),
            Item::SpeedBar => {
                width(node, *shown / FAST);
                if let Some(mut b) = bg {
                    let c = if reborn {
                        if p.powerslide {
                            REBORN_CRIMSON
                        } else {
                            REBORN_CYAN.mix(&REBORN_CRIMSON, ((*shown - 8.5) / 10.5).clamp(0.0, 1.0))
                        }
                    } else {
                        PALE.mix(&ORANGE, ((*shown - 9.0) / 11.0).clamp(0.0, 1.0))
                    };
                    b.set_if_neq(BackgroundColor(c));
                }
            }
            Item::FlowBar => {
                let frac = if reborn { p.reborn_flow() } else { p.flow.percent() / FLOW as f32 };
                if let Some(mut n) = node {
                    let want_w = percent(frac.clamp(0.0, 1.0) * 100.0);
                    if n.width != want_w {
                        n.width = want_w;
                    }
                    if reborn {
                        let want_h = px(5.0 + 3.0 * frac.clamp(0.0, 1.0));
                        if n.height != want_h {
                            n.height = want_h;
                        }
                    }
                }
                if let Some(mut b) = bg {
                    let c = if reborn {
                        REBORN_CYAN.mix(&REBORN_CRIMSON, frac.clamp(0.0, 1.0))
                    } else {
                        flow_color(p.flow.percent())
                    };
                    b.set_if_neq(BackgroundColor(c));
                }
            }
            Item::FlowRow => {
                let want = if reborn {
                    if p.reborn_flow() > 0.04 { Display::Flex } else { Display::None }
                } else if p.flow.chain > 0 || p.flow.percent() > 0.5 {
                    Display::Flex
                } else {
                    Display::None
                };
                if let Some(mut n) = node
                    && n.display != want
                {
                    n.display = want;
                }
            }
            Item::MoveFeed => show(vis, telemetry),
            Item::Feed(_) | Item::Arrow(_) if !telemetry => {}
            Item::Feed(i) => {
                let n = feed.moves.len();
                let f = n.checked_sub(1 + *i as usize).map(|k| feed.moves[k]);
                set(text, f.map_or(String::new(), |f| f.0.label().to_string()));
                let a = if f.is_some() { feed.moves.last().map_or(0.0, |l| fade(l.1, 1.8)) } else { 0.0 };
                if let Some(mut b) = bg {
                    // Sleek low-opacity translucent chip (~0.45 panel opacity).
                    b.set_if_neq(BackgroundColor(SLATE.with_alpha(SLATE.alpha() * 0.54 * a)));
                }
                if let Some((t, age)) = f {
                    // New moves flash white, then settle into their grade's colour (~0.52 opacity).
                    let base = grade_color(t.grade());
                    paint(color, base.mix(&Color::WHITE, (1.0 - age * 4.0).max(0.0)).with_alpha(a * 0.52));
                }
            }
            Item::Arrow(i) => {
                let on = feed.moves.len() > *i as usize;
                set(text, if on { "\u{203A}".to_string() } else { String::new() });
                let a = feed.moves.last().map_or(0.0, |l| fade(l.1, 1.8));
                paint(color, DIM.with_alpha(a * 0.48));
                if let Some(mut b) = bg {
                    b.set_if_neq(BackgroundColor(SLATE.with_alpha(if on { SLATE.alpha() * 0.54 * a } else { 0.0 })));
                }
            }
            Item::Cue => {
                // Dash window: ring closes in as it runs out. Boost: shrinks from full.
                // Falling to one's death on a winch: closes in on the moment to let go.
                let (k, c) = match (p.dash_cue(&player.tune), p.boost_cue(&player.tune)) {
                    _ if let Some((near, now)) = p.save_cue(&player.tune) => (1.0 - near, if now { GREEN } else { AMBER }),
                    (Some(k), _) => (1.0 - k, ORANGE),
                    (_, Some(k)) => (k, if k > 0.0 { Color::srgb(0.45, 1.0, 0.6) } else { PALE }),
                    _ => (-1.0, Color::NONE),
                };
                let d = px(20.0 + 26.0 * k.max(0.0));
                if let Some(mut n) = node
                    && n.width != d
                {
                    (n.width, n.height) = (d, d);
                }
                if let Some(mut b) = border {
                    b.set_if_neq(BorderColor::all(if k >= 0.0 { c.with_alpha(0.9) } else { Color::NONE }));
                }
            }
            Item::Telemetry => show(vis, telemetry),
            Item::Tele(_) | Item::TeleArm(_) if !telemetry => {}
            Item::TeleArm(i) => paint(color, if p.arm_used(*i as usize) { RED.with_alpha(0.55) } else { GREEN }),
            Item::Tele(row) => {
                let (s, c) = if reborn {
                    match row {
                        Tele::Speed => (format!("{:.1} / {:+.1} m/s", p.speed(), p.vel.y), PALE),
                        Tele::Boosts => (format!("{:.0}%", p.reborn_flow() * 100.0), if p.reborn_flow() > 0.5 { CYAN } else { PALE }),
                        Tele::LastBoost => {
                            let r = p.shift_dash_ready();
                            (if r >= 0.999 { "READY".into() } else { format!("{:.1} s", p.reborn_dash_cd) }, if r >= 0.999 { GREEN } else { AMBER })
                        }
                        Tele::LastDash => {
                            let (left, max) = p.reborn_air_charges_left();
                            (format!("{}  {left}/{max}", p.reborn_loadout.primary.short()), REBORN_CYAN)
                        }
                        Tele::LastRoll => {
                            let r = p.reborn_surge_ready();
                            (if r >= 0.999 { "READY".into() } else { format!("{:.1} s", p.reborn_surge_cd) }, if r >= 0.999 { GREEN } else { AMBER })
                        }
                        Tele::State => (format!("{}  {:.*} s", p.state.label(), if p.state_t < 3.0 { 2 } else { (p.state_t < 10.0) as usize }, p.state_t), PALE),
                        Tele::Fall => risk.map_or(("-".into(), DIM), |(r, d)| (format!("{}  {d:.0} m", r.label()), risk_color(r))),
                        Tele::Frame if (time.elapsed_secs() * 5.0) as u32 == ((time.elapsed_secs() - dt) * 5.0) as u32 => continue,
                        Tele::Frame => {
                            let ms = diag.get(&FrameTimeDiagnosticsPlugin::FRAME_TIME).and_then(|d| d.smoothed()).unwrap_or(0.0);
                            (format!("{ms:.1} ms  {:.0} FPS", 1000.0 / ms.max(0.1)), PALE)
                        }
                        Tele::Delay => {
                            let r = pace.as_ref().map_or(default(), |p| p.shown);
                            let held = if r.hold > 0.1 { format!("  held {:.1}", r.hold) } else { String::new() };
                            let said = match r.mouse {
                                Some(m) => format!("mouse {m:.1}  keys {:.1} ms", r.on_screen),
                                None => format!("~{:.1} ms{held}", r.on_screen),
                            };
                            (if r.finished > 0.0 { said } else { "-".into() }, if r.on_screen < 16.0 { GREEN } else { AMBER })
                        }
                        Tele::Arms | Tele::Power | Tele::Downshift => continue,
                    }
                } else {
                    match row {
                        Tele::Speed => (format!("{:.1} / {:+.1} m/s", p.speed(), p.vel.y), PALE),
                        Tele::Boosts => (format!("{}/{}", p.wcb_charges, p.powers().boosts), [RED, AMBER, GREEN][p.wcb_charges.min(2) as usize]),
                        Tele::LastBoost => p.last_boost.map_or(("-".into(), DIM), |b| (format!("{:.0} ms  {}  {:.1} m", b.ms, b.grade.label(), b.height), boost_color(b.grade))),
                        Tele::LastDash => p.last_dash.map_or(("-".into(), DIM), |d| {
                            // Authentic PARKOUR Legacy pink Dash MS readout!
                            (format!("{:.0} ms  +{:.1}  {:.1} m/s", d.ms, d.to - d.from, d.to), Color::srgb(1.0, 0.38, 0.80))
                        }),
                        Tele::LastRoll => p.last_roll.map_or(("-".into(), DIM), |r| (format!("{:.0} ms  {}  -{:.0}", r.lead * 1000.0, r.grade.label(), r.damage), roll_color(r.grade))),
                        Tele::Power => {
                            let k = p.powers();
                            (format!("{:.0}% / {:.0}%", k.climb * 100.0, k.wallrun * 100.0), CYAN)
                        }
                        // Hundredths matter in the first moments; later nobody can read them.
                        Tele::State => (format!("{}  {:.*} s", p.state.label(), if p.state_t < 3.0 { 2 } else { (p.state_t < 10.0) as usize }, p.state_t), PALE),
                        Tele::Fall => risk.map_or(("-".into(), DIM), |(r, d)| (format!("{}  {d:.0} m", r.label()), risk_color(r))),
                        Tele::Downshift => (format!("{}{}", p.downshift_mode.label().to_uppercase(), if p.downshift_boots { " + BOOTS" } else { "" }), PALE),
                        // Five times a second: it is a little different in every picture.
                        Tele::Frame if (time.elapsed_secs() * 5.0) as u32 == ((time.elapsed_secs() - dt) * 5.0) as u32 => continue,
                        Tele::Frame => {
                            let ms = diag.get(&FrameTimeDiagnosticsPlugin::FRAME_TIME).and_then(|d| d.smoothed()).unwrap_or(0.0);
                            (format!("{ms:.1} ms  {:.0} FPS", 1000.0 / ms.max(0.1)), PALE)
                        }
                        Tele::Delay => {
                            // Measured until the card is done; the wait for the screen is an average.
                            let r = pace.as_ref().map_or(default(), |p| p.shown);
                            let held = if r.hold > 0.1 { format!("  held {:.1}", r.hold) } else { String::new() };
                            let said = match r.mouse {
                                Some(m) => format!("mouse {m:.1}  keys {:.1} ms", r.on_screen),
                                None => format!("~{:.1} ms{held}", r.on_screen),
                            };
                            (if r.finished > 0.0 { said } else { "-".into() }, if r.on_screen < 16.0 { GREEN } else { AMBER })
                        }
                        Tele::Arms => continue,
                    }
                };
                set(text, s);
                paint(color, c);
            }
            Item::Boost => {
                if reborn {
                    back(bg, 0.0);
                    set(text, String::new());
                    paint(color, Color::NONE);
                    continue;
                }
                // Counting while the hands are on, then what it came to.
                let live = p.boost_clock().filter(|_| p.state == MoveState::WallClimb && player.bot.is_none());
                let roll = feed.roll.filter(|r| r.1 < 1.9 && feed.boost.is_none_or(|b| b.1 >= r.1));
                let (s, c) = match (live, feed.boost) {
                    _ if !settings.visuals.timing => (String::new(), Color::NONE),
                    (None, _) if roll.is_some() => {
                        let (r, age) = roll.expect("just checked");
                        (format!("ROLL {:.0}ms", r.lead * 1000.0), roll_color(r.grade).with_alpha(fade(age, 1.1)))
                    }
                    _ if player.loadout.glove == Glove::Mastery => (String::new(), Color::NONE),
                    (Some(t), _) => (format!("WCB {:.0}ms", t * 1000.0), boost_color(BoostGrade::of(t, &player.tune)).with_alpha(0.55)),
                    (None, Some((b, age))) if age < 1.9 => (format!("WCB {:.0}ms", b.ms), boost_color(b.grade).with_alpha(fade(age, 1.1))),
                    _ => (String::new(), Color::NONE),
                };
                back(bg, c.alpha());
                set(text, s);
                paint(color, c);
            }
            Item::Notice => {
                let refused = feed.denied.filter(|d| d.1 < 1.7 && d.0 != Denied::Charge);
                let switched = feed.vault.filter(|v| v.1 < 1.4);
                let (s, c) = match (refused, feed.boost) {
                    _ if feed.note.as_ref().is_some_and(|n| n.2 < 1.8) => {
                        let (s, c, age) = feed.note.clone().expect("just checked");
                        (s, c.with_alpha(fade(age, 1.0)))
                    }
                    _ if switched.is_some() => {
                        let (m, age) = switched.unwrap_or_default();
                        (format!("VAULT: {}", m.label().to_uppercase()), vault_color(m).with_alpha(fade(age, 0.6)))
                    }
                    (Some((d, age)), b) if b.is_none_or(|b| b.1 >= age) => {
                        let s = match d {
                            Denied::Arm(0) => "Left arm used until you land",
                            Denied::Arm(_) => "Right arm used until you land",
                            Denied::Boost => "Both climb boosts used until you land",
                            Denied::Grapple => "The winch has had its midair shot: touch down, a pad or a cable first",
                            Denied::Catch => "Too fast to hold on: press Down just before you catch it",
                            Denied::Axe => "All three axes thrown until you land",
                            Denied::Pierce => "The redirector works once in midair",
                            Denied::Upshift => "The leg has had its midair kick",
                            Denied::Lines => "All three cables are out: face one and press again to take it back",
                            Denied::LineBlocked => "No room for a cable from there to here",
                            Denied::Sword => "Nothing to cut through here",
                            Denied::Charge => "",
                            Denied::Slide => "No legs left to slide on: they come back on your feet",
                            Denied::Downshift => "Downshift is set to need Impact Boots",
                        };
                        (s.to_string(), PALE.with_alpha(0.85 * fade(age, 0.9)))
                    }
                    (_, b) if feed.dash.is_some_and(|d| d.1 < 1.6 && b.is_none_or(|b| b.1 >= d.1)) => {
                        let (d, age) = feed.dash.expect("just checked");
                        (format!("{} {:.0}ms  +{:.1}", if d.charged { "CHARGED DASH" } else { "DASH" }, d.ms, d.to - d.from), if d.charged { GREEN } else { ORANGE }.with_alpha(fade(age, 0.8)))
                    }
                    _ if feed.roll.is_some_and(|r| r.1 < 1.9 && feed.boost.is_none_or(|b| b.1 >= r.1)) && settings.visuals.timing => {
                        let (r, age) = feed.roll.expect("just checked");
                        let cost = if r.damage >= 1.0 { format!("{}  -{:.0} health", r.grade.label(), r.damage) } else { r.grade.label().to_string() };
                        (cost, roll_color(r.grade).with_alpha(0.9 * fade(age, 1.1)))
                    }
                    // One glove expects its owner to know.
                    _ if player.loadout.glove == Glove::Mastery => (String::new(), Color::NONE),
                    (_, Some((b, age))) if age < 1.9 && settings.visuals.timing => (format!("{}  +{:.1} m", b.grade.label(), b.height), boost_color(b.grade).with_alpha(0.9 * fade(age, 1.1))),
                    _ => (String::new(), Color::NONE),
                };
                back(bg, c.alpha());
                set(text, s);
                paint(color, c);
            }
            Item::Prompt => {
                let key = settings.binds.short(if near.anchor.is_some() && p.powers().anchor { Action::UseRightArmGear } else { Action::UseLeftArmGear });
                let set_key = settings.binds.short(Action::UseBackGear);
                let lever_prompt = if reborn {
                    city.city
                        .features
                        .lever_near(p.pos, 2.8)
                        .filter(|(_, lv)| !world.door_open(lv.door))
                        .map(|_| format!("[{}] PULL LEVER  (BLAST GATE)", settings.binds.short(Action::Interact).to_uppercase()))
                } else {
                    None
                };
                let (s, c) = if p.state == MoveState::Dead || p.scoped {
                    (String::new(), Color::NONE)
                } else if let Some(msg) = lever_prompt {
                    (msg, REBORN_CRIMSON)
                } else if p.line_start.is_some() {
                    match p.line_end(world, &player.tune) {
                        Some((a, b)) => (format!("[{set_key}] CABLE  {:.0} m", a.distance(b)), GREEN),
                        // Too close to the first pole yet, or something in the way.
                        None if p.line_start.is_some_and(|s| s.distance(p.pos) < 7.0) => ("GO TO THE OTHER END".into(), CYAN),
                        None if p.grounded => ("NO ROOM FOR A CABLE HERE".into(), AMBER),
                        None => (String::new(), Color::NONE),
                    }
                } else if near.anchor.is_some() {
                    (format!("[ATTACH] [{key}]"), CYAN)
                } else if near.line {
                    (format!("[GRAB] [{key}]"), CYAN)
                } else if p.can.is_some() && !p.grounded {
                    (format!("[{}] HOP", settings.binds.short(Action::UpMovement)), GREEN)
                } else {
                    (String::new(), Color::NONE)
                };
                back(bg, if s.is_empty() { 0.0 } else { 1.0 });
                set(text, s);
                paint(color, c);
            }
            Item::Scope => show(vis, p.scoped),
            Item::ScopeText => {
                if p.scoped {
                    let eye = p.anchor() + Vec3::Y * p.eye_height();
                    let hit = world.cast_ray(eye, look_dir(player.yaw, player.pitch), 900.0);
                    if reborn {
                        let zoom = player.cam.scope.max(2.0);
                        let s = match hit {
                            Some(h) => format!("BINOCULARS  x{zoom:.1}  ·  RANGE {:.1} m  ·  ALT {:+.0} m", h.dist, h.point.y - eye.y),
                            None => format!("BINOCULARS  x{zoom:.1}  ·  RANGE ---"),
                        };
                        set(text, s);
                    } else {
                        let far = hit.map_or("---".into(), |h| format!("{:.0} m", h.dist));
                        set(text, format!("x{:.1}   {far}", player.cam.scope.max(2.0)));
                    }
                }
            }
            Item::Vault => {
                if reborn {
                    let ready = p.shift_dash_ready() >= 0.999;
                    let s = if ready {
                        format!("FLOW {:3.0}%   |   SHIFT DASH READY", p.reborn_flow() * 100.0)
                    } else {
                        format!("FLOW {:3.0}%   |   DASH {:.1} s", p.reborn_flow() * 100.0, p.reborn_dash_cd)
                    };
                    if let Some(mut b) = bg {
                        b.set_if_neq(BackgroundColor(Color::NONE));
                    }
                    set(text, s);
                    paint(color, if ready { CYAN } else { PALE.with_alpha(0.78) });
                    continue;
                }
                let key = settings.binds.short(Action::VaultSwap);
                // Up pressed now would go over something: say so, and how.
                let ready = p.vault_ahead(world, &player.tune) || p.lip_ahead(world, &player.tune);
                if let Some(mut b) = bg {
                    b.set_if_neq(BackgroundColor(if ready { vault_color(p.vault_mode).with_alpha(0.34) } else { Color::NONE }));
                }
                let (s, c) = match p.vault_control {
                    _ if ready => (
                        format!("[{}]  {}", settings.binds.short(Action::UpMovement), if p.vault_control == VaultControl::Auto { "VAULT".into() } else { format!("{} VAULT", p.vault_mode.label().to_uppercase()) }),
                        Color::WHITE,
                    ),
                    VaultControl::Toggle => (format!("[{key}]  VAULT: {}", p.vault_mode.label().to_uppercase()), vault_color(p.vault_mode)),
                    VaultControl::Auto => ("VAULT: BY PRESS".to_string(), PALE),
                };
                set(text, s);
                paint(color, c);
            }
            Item::Hint => {
                let s = match p.state {
                    MoveState::Dead => "Too far without a timed roll or truss catch".to_string(),
                    MoveState::Stagger => with_keys("Tap {DownMovement} right before the ground to roll", &settings.binds),
                    _ if trials.active.is_none() && contest.now == Now::Free => {
                        let shown_tip = if reborn {
                            if tip.is_empty() { "" } else { REBORN_TIPS[(tips.age as usize) % REBORN_TIPS.len()] }
                        } else {
                            tip
                        };
                        with_keys(shown_tip, &settings.binds)
                    }
                    _ => String::new(),
                };
                if let Some(mut b) = bg {
                    b.set_if_neq(BackgroundColor(if s.is_empty() { Color::NONE } else { SLATE }));
                }
                set(text, s);
            }
            Item::Slot(i) => {
                if reborn && *i == 4 {
                    if let Some(mut n) = node
                        && n.display != Display::None
                    {
                        n.display = Display::None;
                    }
                    continue;
                }
                if let Some(mut n) = node {
                    let want = Display::Flex;
                    if n.display != want {
                        n.display = want;
                    }
                }
                if let Some(mut b) = bg {
                    let live = if reborn {
                        match i {
                            0 => p.state.is_wallrun() || p.state == MoveState::WallClimb,
                            1 => matches!(p.state, MoveState::Tether | MoveState::Swing) || p.afterboost.active,
                            2 => p.state == MoveState::Glide || p.state == MoveState::Zipline,
                            3 => p.scoped || p.reborn_surge_t > 0.0,
                            _ => false,
                        }
                    } else {
                        match i {
                            0 => p.rope.is_some_and(|r| r.kind == RopeKind::Anchor) && p.powers().anchor,
                            1 => matches!(p.state, MoveState::MagHang | MoveState::WallSlide | MoveState::Swing | MoveState::AxeHang | MoveState::Tether) || (p.state.is_wallrun() && p.powergrip && p.loadout.left == LeftGear::Clamp),
                            2 => p.flying() || p.overdrive > 0.0 || p.deck.is_some() || p.deck_armed || p.auto_phase || p.uncapped || p.line_start.is_some(),
                            3 => p.blink_target().is_some() || p.scoped || p.radio > 0,
                            4 => p.can.is_some(),
                            _ => false,
                        }
                    };
                    b.set_if_neq(BackgroundColor(if live {
                        if reborn { REBORN_CRIMSON.with_alpha(0.38) } else { ORANGE.with_alpha(0.42) }
                    } else {
                        Color::NONE
                    }));
                }
            }
            Item::SlotKey(i) | Item::SlotName(i) => {
                if reborn {
                    let rl = p.reborn_loadout;
                    let (left_c, max_c) = p.reborn_air_charges_left();
                    let primary_lbl = if rl.primary.has_tiers() {
                        let t_lbl = match rl.primary_tier() { 1 => "I", 2 => "II", _ => "III" };
                        format!("{} {t_lbl} {}", rl.primary.short(), pips_of(left_c as usize, max_c as usize))
                    } else {
                        rl.primary.short().to_string()
                    };
                    let util_lbl = match (rl.binoculars, rl.surge) {
                        (true, true) => "Bino / Surge",
                        (true, false) => "Binoculars",
                        (false, true) => if p.reborn_surge_cd > 0.0 { "Surge CD" } else { "Surge" },
                        (false, false) => "None",
                    };
                    let (k, nm, on) = match i {
                        0 => ("GLOVE".into(), rl.glove.short().to_string(), true),
                        1..=3 if city.city.is_lava_map => (["", "PRIMARY", "CABLE", "UTILITY"][*i as usize].into(), "Stowed".into(), false),
                        1 => (settings.binds.short(Action::UseLeftArmGear).to_string(), primary_lbl, true),
                        2 => (settings.binds.short(Action::UseBackGear).to_string(), rl.cable.short().to_string(), true),
                        3 => (format!("{}/{}", settings.binds.short(Action::UseRightLeg), settings.binds.short(Action::UseLeftLeg)), util_lbl.to_string(), rl.binoculars || rl.surge),
                        _ => (String::new(), String::new(), false),
                    };
                    if matches!(item, Item::SlotKey(_)) {
                        set(text, k.to_uppercase());
                        paint(color, if on { CYAN } else { FAINT });
                    } else {
                        // Keep `Grappler` substring present for Yank/Swing clarity & HUD isolation test.
                        let disp = if *i == 1 && on && matches!(rl.primary, shared::loadout::RebornPrimary::SwingGrappler | shared::loadout::RebornPrimary::YankGrappler) {
                            format!("{} Grappler", nm.split(' ').next().unwrap_or(&nm))
                        } else {
                            nm
                        };
                        set(text, disp);
                        paint(color, if on { PALE } else { FAINT });
                    }
                    continue;
                }
                let l = &player.loadout;
                let key = |a: Action| settings.binds.short(a);
                // They only say something once one is gone.
                let pips = |have: usize, of: usize| if have >= of { String::new() } else { pips_of(have, of) };
                let out = |n: usize, of: usize| if n == 0 { String::new() } else { pips_of(n, of) };
                let name = match i {
                    0 if l.glove == Glove::AnchorHook => format!("{}  Hook  {:.0} m", key(Action::UseRightArmGear), p.tether_reach(&player.tune)),
                    0 => l.glove.name().to_string(),
                    1 => match l.left {
                        LeftGear::None => "Free".to_string(),
                        LeftGear::IceAxe => format!("{}  Axe {}", key(Action::UseLeftArmGear), pips(p.axe_ammo as usize, AXE_AIR as usize)),
                        LeftGear::Redirector => format!("{}  Redirect {}", key(Action::UseLeftArmGear), pips(p.pierce_ready as usize, 1)),
                        LeftGear::Pulse => format!("{}  Pulse {}", key(Action::UseLeftArmGear), pips(p.pulse_charges(&player.tune).0 as usize, player.tune.pulse_charges as usize)),
                        LeftGear::Grappler => format!("{}  Winch {}", key(Action::UseLeftArmGear), pips(p.grapple_air_ammo as usize, HOOK_AIR as usize)),
                        g => format!("{}  {}", key(Action::UseLeftArmGear), g.name()),
                    },
                    2 => match l.back {
                        BackGear::None => "Free".to_string(),
                        _ if p.overdrive > 0.0 => format!("{}  PULL OUT  {:.0} s", key(Action::UseBackGear), p.overdrive.ceil()),
                        BackGear::ZipPack => format!("{}  Cables {}", key(Action::UseBackGear), out(p.lines.len(), shared::protocol::MAX_LINES)),
                        BackGear::Sword if p.auto_phase => format!("{}  Sword  AUTO", key(Action::UseBackGear)),
                        BackGear::Deck if p.deck_armed => format!("{}  Deck  READY", key(Action::UseBackGear)),
                        BackGear::Uncapper => format!("{}  {}", key(Action::UseBackGear), if p.uncapped { "UNCAPPED" } else { "Cap 75 m/s" }),
            BackGear::RocketLauncher => format!("{}  Impulse RPG", key(Action::UseBackGear)),
                        BackGear::Springs => format!("{}  Springs {}", key(Action::UseBackGear), out(p.springs.len(), shared::protocol::MAX_SPRINGS)),
                        g => format!("{}  {}", key(Action::UseBackGear), g.name()),
                    },
                    3 => match l.leg {
                        LegGear::None => "Free".to_string(),
                        LegGear::Thrusters if p.thrusters_key => format!("{}  Thrust {}", key(Action::UseRightLeg), pips(p.jet_ready() as usize, 1)),
                        LegGear::Thrusters => format!("{}+{}  Thrust {}", key(Action::Crouch), key(Action::UpMovement), pips(p.jet_ready() as usize, 1)),
                        LegGear::Scope if p.scoped => format!("{}  Scope x{:.1}", key(Action::UseRightLeg), player.cam.scope.max(2.0)),
                        LegGear::Radio if p.radio > 0 => format!("{}  {}", key(Action::UseRightLeg), crate::audio::STATION[p.radio as usize - 1]),
                        g => format!("{}  {}", key(Action::UseRightLeg), g.name()),
                    },
                    _ => match l.hip {
                        HipGear::None => "Free".to_string(),
                        HipGear::CyberLeg => format!("{}  Upshift {}", key(Action::UseLeftLeg), pips(p.upshift_ready as usize, 1)),
                        g => format!("{}  {}", key(Action::UseLeftLeg), g.name()),
                    },
                };
                // The key first, or where it is worn if there is nothing to press.
                let (press, name) = name.split_once("  ").unwrap_or(("", &name));
                if matches!(item, Item::SlotKey(_)) {
                    set(text, if press.is_empty() { ["RIGHT ARM", "LEFT ARM", "BACK", "RIGHT LEG", "LEFT LEG"][(*i).min(4) as usize].into() } else { press.to_uppercase() });
                    paint(color, if press.is_empty() { FAINT } else { CYAN });
                } else {
                    set(text, name.into());
                    paint(color, if press.is_empty() && *i > 0 { FAINT } else { PALE });
                }
            }
            Item::SlotBar(i) => width(node, slots[*i as usize % 5].unwrap_or(1.0)),
            Item::SlotTrack(i) => show(vis, slots[*i as usize % 5].is_some_and(|k| k < 0.999)),
            Item::GearKey => set(text, format!("{}  {}", settings.binds.short(Action::Loadout), if reborn { "Reborn Kit" } else { "Gear & Gloves" })),
            Item::Level => {
                let sandbox = if profile.data.sandbox { "   Sandbox" } else { "" };
                set(text, format!("Level {}{sandbox}", profile.data.level()));
            }
            Item::LevelBar => width(node, level_of(profile.data.xp).1),
            Item::Stash => {
                set(text, stash.0.map_or(String::new(), |(r, d)| format!("{} stash  {d:.0} m", crate::stash::name(r))));
                if let Some(mut b) = bg {
                    b.set_if_neq(BackgroundColor(if stash.0.is_some() { SLATE } else { Color::NONE }));
                }
                if let Some((r, _)) = stash.0 {
                    paint(color, Color::LinearRgba(crate::stash::color(r).mix(&LinearRgba::WHITE, 0.30)));
                }
            }
            Item::Gains => {
                set(text, profile.gains.iter().map(|g| format!("+{} XP  {}", g.0, g.1)).collect::<Vec<_>>().join("\n"));
                let a = profile.gains.last().map_or(0.0, |g| fade(g.2, 2.8));
                paint(color, ORANGE.with_alpha(a));
                back(bg, a);
            }
            Item::Side(i) => {
                if let Some(mut b) = bg {
                    // Lit while that arm has its run, a dull red once it is spent.
                    b.set_if_neq(BackgroundColor(match near.sides[*i as usize] {
                        Some(true) => CYAN.with_alpha(0.95),
                        Some(false) => RED.with_alpha(0.45),
                        None => Color::NONE,
                    }));
                }
            }
            Item::Edge => {
                if let Some(mut b) = bg {
                    b.set_if_neq(BackgroundColor(if near.ledge { PALE.with_alpha(0.95) } else { Color::NONE }));
                }
            }
            Item::Lock => {
                let on = near.target.is_some() || near.grip;
                if let Some(mut b) = border {
                    let c = if near.grip { grade_color(Grade::Gear) } else { CYAN };
                    b.set_if_neq(BorderColor::all(if on { c.with_alpha(0.95) } else { Color::NONE }));
                }
            }
            Item::Dot => {
                if let Some(mut b) = bg {
                    b.set_if_neq(BackgroundColor(if near.target.is_some() { CYAN } else { Color::srgba(1.0, 1.0, 1.0, 0.80) }));
                }
            }
            Item::Chat(i) => {
                let line = session.feed.iter().rev().nth(*i as usize).filter(|l| chat.open || l.age < 10.0);
                let a = line.map_or(0.0, |l| if chat.open { 1.0 } else { fade(l.age, 8.5) });
                set(text, line.map_or(String::new(), |l| l.text.clone()));
                if let Some(mut b) = bg {
                    b.set_if_neq(BackgroundColor(SLATE.with_alpha(SLATE.alpha() * a)));
                }
                if let Some(l) = line {
                    paint(color, l.color.with_alpha(a));
                }
            }
            Item::ChatInput => {
                show(vis, chat.open);
                if let Some(k) = kids
                    && let Ok(mut t) = inner.get_mut(k[0])
                {
                    let s = format!("Say: {}_", chat.text);
                    if t.0 != s {
                        t.0 = s;
                    }
                }
            }
            Item::AfterboostRoot | Item::AfterboostLabel | Item::AfterboostSweet | Item::AfterboostCursor => {
                let qa_preview = reborn && args.ui.as_deref() == Some("reborn_tech");
                let ab = p.afterboost_hud().or_else(|| {
                    qa_preview.then_some(AfterboostHud {
                        progress: 0.48,
                        sweet_start_norm: 0.30,
                        sweet_end_norm: 0.66,
                        grade: AfterboostGrade::None,
                        active: true,
                        source_label: "POWERSLIDE",
                    })
                });
                match (item, ab) {
                    (Item::AfterboostRoot, Some(_)) => show(vis, true),
                    (Item::AfterboostRoot, None) => show(vis, false),
                    (Item::AfterboostLabel, Some(h)) => {
                        let (lbl, col) = match h.grade {
                            AfterboostGrade::Good => ("AFTERBOOST  1.15x!".to_string(), GREEN),
                            AfterboostGrade::Miss => ("MISTIMED".to_string(), RED),
                            AfterboostGrade::None => (format!("{}  ·  AFTERBOOST  [SPACE]", h.source_label), REBORN_CYAN),
                        };
                        set(text, lbl);
                        paint(color, col);
                    }
                    (Item::AfterboostSweet, Some(h)) => {
                        if let Some(mut n) = node {
                            n.left = percent(h.sweet_start_norm * 100.0);
                            n.width = percent((h.sweet_end_norm - h.sweet_start_norm) * 100.0);
                        }
                        if let Some(mut b) = bg {
                            let c = match h.grade {
                                AfterboostGrade::Good => GREEN.with_alpha(0.75),
                                AfterboostGrade::Miss => RED.with_alpha(0.35),
                                AfterboostGrade::None => AMBER.with_alpha(0.68),
                            };
                            b.set_if_neq(BackgroundColor(c));
                        }
                    }
                    (Item::AfterboostCursor, Some(h)) => {
                        if let Some(mut n) = node {
                            n.left = percent((h.progress * 98.0).clamp(0.0, 98.0));
                        }
                        if let Some(mut b) = bg {
                            let c = match h.grade {
                                AfterboostGrade::Good => GREEN,
                                AfterboostGrade::Miss => RED,
                                AfterboostGrade::None => Color::WHITE,
                            };
                            b.set_if_neq(BackgroundColor(c));
                        }
                    }
                    _ => {}
                }
            }
            Item::SaveStrip => {
                let show_strip = feed.save_timer > 0.0;
                if let Some(mut v) = vis {
                    v.set_if_neq(if show_strip { Visibility::Inherited } else { Visibility::Hidden });
                }
                if !show_strip {
                    set(text, String::new());
                    if let Some(mut b) = bg {
                        b.set_if_neq(BackgroundColor(Color::NONE));
                    }
                    paint(color, Color::NONE);
                    continue;
                }
                let alpha = (feed.save_timer / 0.45).clamp(0.0, 1.0);
                let key = shared::progress::saved_key(city.city.mode, city.city.seed);
                let slots = profile.data.saved_positions.get(&key);
                let active = slots.map_or(0, |s| s.active);
                let mut nums = String::with_capacity(16);
                for idx in 0..shared::saved_pos::SAVE_SLOTS {
                    let filled = slots.is_some_and(|s| s.get(idx).is_some());
                    if idx > 0 {
                        nums.push(' ');
                    }
                    if idx == active {
                        nums.push('[');
                        nums.push(char::from(b'1' + idx as u8));
                        if filled {
                            nums.push('*');
                        }
                        nums.push(']');
                    } else {
                        nums.push(char::from(b'1' + idx as u8));
                        if filled {
                            nums.push('*');
                        }
                    }
                }
                let (note_str, ink) = match &feed.save_note {
                    Some((msg, col)) => (format!("  |  {msg}"), *col),
                    None => (String::new(), PALE),
                };
                set(text, format!("POS  {nums}{note_str}"));
                if let Some(mut b) = bg {
                    b.set_if_neq(BackgroundColor(SLATE.with_alpha(SLATE.alpha() * 0.90 * alpha)));
                }
                paint(color, ink.with_alpha(alpha));
            }
        }
    }
}

/// Charges as pips, full ones first.
fn pips_of(have: usize, of: usize) -> String {
    (0..of).map(|k| if k < have { '\u{25CF}' } else { '\u{25CB}' }).collect()
}

/// How far what is worn in each slot has come back, for whatever has a wait at all.
fn slot_shares(player: &Player, reborn: bool) -> [Option<f32>; 5] {
    if reborn {
        let p = &player.sim;
        return [
            None,
            Some(1.0 - p.left_cooldown()),
            p.flight_left(&player.tune).map(|f| f.0),
            Some(p.reborn_surge_ready()),
            None,
        ];
    }
    let (p, l) = (&player.sim, &player.loadout);
    let left = match l.left {
        LeftGear::None => None,
        LeftGear::Pulse => {
            let (n, k) = p.pulse_charges(&player.tune);
            Some((n as f32 + k) / player.tune.pulse_charges as f32)
        }
        _ => Some(1.0 - p.left_cooldown()),
    };
    // Wings and the stim have a gauge of their own.
    let back = (!matches!(l.back, BackGear::None | BackGear::Glider | BackGear::Wingsuit | BackGear::Overdrive)).then(|| p.back_charge(&player.tune));
    let leg = match l.leg {
        LegGear::None | LegGear::Thrusters => None,
        _ => Some(1.0 - p.leg_cooldown()),
    };
    [None, left, back, leg, (l.hip != HipGear::None).then(|| 1.0 - p.hip_cooldown())]
}

/// Never constructed: only keeps the two `Text` queries above disjoint.
#[derive(Component)]
pub struct ChildOfInput;

/// Names over players, titles over start gates, distance to the next ring.
#[allow(clippy::too_many_arguments)]
pub fn labels(
    session: Res<Session>,
    (trials, contest, jobs, racing, school, ghosts): (Res<Trials>, Res<Contest>, Res<Jobs>, Res<Racing>, Res<School>, Res<Ghosts>),
    (city, settings): (Res<CityRes>, Res<Settings>),
    player: Res<Player>,
    camera: Query<(&Camera, &Transform), With<MainCamera>>,
    ui: Res<UiScale>,
    windows: Query<&Window>,
    mut q: Query<(&WorldLabel, &mut Text, &mut UiTransform, &mut TextColor, &mut Visibility, &ComputedNode)>,
) {
    let Ok((cam, tf)) = camera.single() else { return };
    // The city may be drawn smaller than the window these labels are on.
    let whole = windows.single().map_or(Vec2::ONE, |w| w.size());
    let enlarged = cam.logical_viewport_size().map_or(Vec2::ONE, |s| whole / s.max(Vec2::ONE));
    let eye = tf.translation;
    let mut wanted: Vec<(Vec3, String, Color)> = Vec::new();
    for r in session.remotes.values() {
        let Some(s) = r.shown else { continue };
        let at = s.pos + Vec3::Y * 2.25;
        let d = at.distance(eye);
        let rank = shared::modes::RankTier::from_u8(r.rank_tier).short();
        let name = if r.outfit.level > 0 { format!("[{rank}] Lv {}  {}", r.outfit.level, r.name) } else { format!("[{rank}] {}", r.name) };
        let far = if d > 25.0 { format!("{name}\n{d:.0} m") } else { name };
        wanted.push((at, far, Color::LinearRgba(rig::accent(r.color)).mix(&Color::WHITE, 0.62)));
    }
    for (at, on) in ghosts.at.iter().zip(&ghosts.on) {
        if let (Some(at), Some((_, _, name))) = (at, on) {
            wanted.push((*at + Vec3::Y * 2.15, name.clone(), Color::srgba(0.80, 0.90, 1.0, 0.75)));
        }
    }
    let here = player.sim.pos;
    let way = |at: Vec3| (at + Vec3::Y * (GATE_LIFT + 2.9), format!("{:.0} m", at.distance(here)), ORANGE, true);
    let line = |at: Vec3, name: &str, near: String, c: Color| {
        let d = at.distance(here);
        let landmark = name.contains("Tower") || name.contains("Spire") || name.contains("Ascent");
        let cap = if landmark { 420.0 } else { 220.0 };
        (d < cap).then(|| (at + Vec3::Y * (GATE_LIFT + 3.1), format!("{name}\n{}", if d < 60.0 { near } else { format!("{d:.0} m") }), c, false))
    };
    const TRIAL: Color = Color::srgb(0.45, 1.0, 0.88);
    const RACE: Color = Color::srgb(1.0, 0.55, 0.72);
    let mut wanted: Vec<(Vec3, String, Color, bool)> = wanted.into_iter().map(|(p, s, c)| (p, s, c, true)).collect();
    let c = &city.city;
    if let Some(k) = trials.active {
        wanted.extend(c.courses[k].gates.get(trials.next_gate()).map(|g| way(*g)));
    } else {
        match contest.now {
            Now::Trial(k, _) => wanted.push(way(c.courses[k].gates[0])),
            Now::Mission(m) => wanted.extend(jobs.goal(&c.missions[m]).map(way)),
            Now::Race(r) => wanted.extend(racing.time().and_then(|_| c.races[r].gates.get(racing.next_gate())).map(|g| way(*g))),
            Now::Lesson(..) => wanted.extend(school.lesson(c).map(|l| way(l.ring))),
            Now::Free => {
                let mut roam: Vec<(Vec3, String, Color, bool)> = Vec::new();
                for (i, k) in c.courses.iter().enumerate() {
                    let best = trials.best.get(i).map_or(0, |b| b[!player.loadout.trial_legal() as usize].ms);
                    let near = if !k.kit.worn(&player.loadout) { format!("needs the {}", k.kit.name()) } else if best > 0 { format!("best {}", format_ms(best)) } else { k.blurb.into() };
                    roam.extend(line(k.gates[0], k.name, near, TRIAL));
                }
                for k in &c.races {
                    roam.extend(line(k.gates[0], k.name, format!("race   [{}]", settings.binds.short(Action::RaceBoard)), RACE));
                }
                for m in &c.missions {
                    roam.extend(line(m.start, m.name, format!("{}   [{}]", m.kind.name(), settings.binds.short(Action::MissionBoard)), AMBER));
                }
                // De-clutter: keep at most the nearest 6 free-roam world labels.
                roam.sort_by(|a, b| a.0.distance(eye).total_cmp(&b.0.distance(eye)));
                roam.truncate(6);
                wanted.extend(roam);
            }
        }
    }
    wanted.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| a.0.distance(eye).total_cmp(&b.0.distance(eye))));
    let gt = GlobalTransform::from(*tf);
    let mut placed: Vec<Rect> = Vec::new();
    let mut placed_centers: Vec<Vec2> = Vec::new();
    let mut slots: Vec<_> = q.iter_mut().collect();
    // Highest-priority & nearest first, so what matters keeps its place and stacked duplicates hide.
    slots.sort_by_key(|s| s.0.0);
    for (l, mut t, mut n, mut c, mut v, size) in slots {
        let screen = wanted.get(l.0).and_then(|w| cam.world_to_viewport(&gt, w.0).ok().map(|p| (p, w)));
        let Some((at, (_, s, color, priority))) = screen else {
            v.set_if_neq(Visibility::Hidden);
            continue;
        };
        let half = size.size * size.inverse_scale_factor * 0.5;
        let center = at * enlarged / ui.0 - Vec2::Y * half.y;
        // Suppress lower-priority free-roam markers stacked within 28 px of a higher-priority label.
        if !*priority && placed_centers.iter().any(|p| p.distance(center) < 28.0) {
            v.set_if_neq(Visibility::Hidden);
            continue;
        }
        v.set_if_neq(Visibility::Inherited);
        if t.0 != *s {
            t.0 = s.clone();
        }
        c.set_if_neq(TextColor(*color));
        let spot = make_room(&placed, Rect::from_center_half_size(center, half));
        placed.push(spot);
        placed_centers.push(spot.center());
        // Pushed, not laid out: nothing else moves for it.
        n.set_if_neq(UiTransform::from_translation(Val2::px(spot.min.x.round(), spot.min.y.round())));
    }
}

/// `[F] Open` right on the door, at the height of its handle.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn door(
    (sensed, player, city, settings): (Res<Sensed>, Res<Player>, Res<CityRes>, Res<Settings>),
    camera: Query<(&Camera, &Transform), With<MainCamera>>,
    ui: Res<UiScale>,
    windows: Query<&Window>,
    mut whole: Query<(&DoorPrompt, &mut UiTransform, &mut Visibility, &ComputedNode), Without<Text>>,
    mut words: Query<(&DoorPrompt, &mut Text)>,
) {
    let (Ok((cam, tf)), Ok((_, mut n, mut v, size))) = (camera.single(), whole.single_mut()) else { return };
    let whole = windows.single().map_or(Vec2::ONE, |w| w.size());
    let enlarged = cam.logical_viewport_size().map_or(Vec2::ONE, |s| whole / s.max(Vec2::ONE));
    let at = sensed.0.door.filter(|_| player.bot.is_none()).and_then(|(i, open)| {
        let d = city.city.features.doors.get(i)?;
        let p = cam.world_to_viewport(&GlobalTransform::from(*tf), d.pos + Vec3::Y * 1.32).ok()?;
        Some((p * enlarged / ui.0, open))
    });
    let Some((at, open)) = at else {
        v.set_if_neq(Visibility::Hidden);
        return;
    };
    v.set_if_neq(Visibility::Inherited);
    for (what, mut t) in &mut words {
        let s = if *what == DoorPrompt::Key { settings.binds.short(Action::Interact).to_uppercase() } else if open { "Close".into() } else { "Open".into() };
        if t.0 != s {
            t.0 = s;
        }
    }
    // Always all of it on the screen, and out of the way of the crosshair.
    let (half, room) = (size.size * size.inverse_scale_factor * 0.5, whole / ui.0);
    let mut at = at.clamp(half + 24.0, (room - half - 24.0).max(half + 24.0));
    let off = at - room * 0.5;
    if off.x.abs() < half.x + 26.0 && off.y.abs() < half.y + 26.0 {
        at.y = room.y * 0.5 + half.y + 26.0;
    }
    n.set_if_neq(UiTransform::from_translation(Val2::px((at.x - half.x).round(), (at.y - half.y).round())));
}

/// World-projected target-lock reticle bracket right on the aimed Reborn grapple point.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn grapple_lock(
    (sensed, player, menu): (Res<Sensed>, Res<Player>, Res<crate::menu::Menu>),
    camera: Query<(&Camera, &Transform), With<MainCamera>>,
    ui: Res<UiScale>,
    windows: Query<&Window>,
    mut root: Query<(&mut UiTransform, &mut Visibility, &ComputedNode), With<GrappleLockRoot>>,
    mut bracket: Query<(&mut BorderColor, &mut BackgroundColor), With<GrappleLockBracket>>,
    mut label: Query<(&mut Text, &mut TextColor), With<GrappleLockText>>,
) {
    let (Ok((cam, tf)), Ok((mut n, mut vis, size))) = (camera.single(), root.single_mut()) else { return };
    let show_ok = player.sim.is_reborn()
        && player.bot.is_none()
        && menu.page == crate::menu::Page::Closed
        && player.showroom.is_none()
        && player.sim.cable().is_none();
    let Some(pt) = sensed.0.lock_point.filter(|_| show_ok) else {
        vis.set_if_neq(Visibility::Hidden);
        return;
    };
    let Ok(vp) = cam.world_to_viewport(&GlobalTransform::from(*tf), pt) else {
        vis.set_if_neq(Visibility::Hidden);
        return;
    };
    let whole = windows.single().map_or(Vec2::ONE, |w| w.size());
    let enlarged = cam.logical_viewport_size().map_or(Vec2::ONE, |s| whole / s.max(Vec2::ONE));
    let half = size.size * size.inverse_scale_factor * 0.5;
    let room = whole / ui.0;
    let at = (vp * enlarged / ui.0).clamp(half + 12.0, (room - half - 12.0).max(half + 12.0));
    let dist = sensed.0.target.unwrap_or_else(|| pt.distance(tf.translation));
    let accent = match player.sim.reborn_loadout.primary {
        shared::loadout::RebornPrimary::SwingGrappler => Color::srgb(1.0, 0.42, 0.16),
        shared::loadout::RebornPrimary::YankGrappler if player.sim.reborn_loadout.yank_tier >= 3 => Color::srgb(1.0, 0.78, 0.22),
        _ => Color::srgb(0.18, 0.96, 0.78),
    };
    if let Ok((mut bc, mut bg)) = bracket.single_mut() {
        bc.set_if_neq(BorderColor::all(accent));
        bg.set_if_neq(BackgroundColor(accent.with_alpha(0.14)));
    }
    if let Ok((mut txt, mut tc)) = label.single_mut() {
        let s = format!("{dist:.0} m  [E]");
        if txt.0 != s {
            txt.0 = s;
        }
        tc.set_if_neq(TextColor(accent));
    }
    vis.set_if_neq(Visibility::Inherited);
    n.set_if_neq(UiTransform::from_translation(Val2::px((at.x - half.x).round(), (at.y - 16.0).round())));
}

/// Move a label up until it is clear of those already placed.
fn make_room(placed: &[Rect], mut r: Rect) -> Rect {
    // Each move passes at least one label, so this ends.
    while let Some(hit) = placed.iter().find(|p| !p.intersect(r).is_empty()) {
        let lift = r.max.y - hit.min.y + 3.0;
        r.min.y -= lift;
        r.max.y -= lift;
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the display had to do since the last look, by kind.
    #[derive(Resource, Default)]
    struct Work(std::collections::BTreeMap<&'static str, usize>);

    fn worked<C: Component>(what: &'static str) -> impl FnMut(Query<Option<&Name>, (Changed<C>, With<Node>)>, ResMut<Work>) {
        move |q, mut w| {
            let n = q.iter().count();
            if n > 0 {
                *w.0.entry(what).or_default() += n;
            }
        }
    }

    /// Somebody stands on a roof and nothing goes on: the display is drawn as it is, and
    /// nothing in it is written, measured or laid out anew.
    #[test]
    fn a_display_at_rest_does_nothing() {
        for telemetry in [false, true] {
            let mut g = crate::harness::Game::playing();
            {
                let mut s = g.app.world_mut().resource_mut::<crate::settings::Settings>();
                s.gameplay.telemetry = telemetry;
            }
            g.app.init_resource::<Work>().add_systems(
                Last,
                (
                    worked::<Node>("Node"),
                    worked::<ComputedNode>("ComputedNode"),
                    worked::<Text>("Text"),
                    worked::<TextFont>("TextFont"),
                    worked::<TextColor>("TextColor"),
                    worked::<bevy::text::TextLayoutInfo>("TextLayoutInfo"),
                    worked::<BackgroundColor>("BackgroundColor"),
                    worked::<BorderColor>("BorderColor"),
                    worked::<ImageNode>("ImageNode"),
                    worked::<Visibility>("Visibility"),
                    worked::<UiTransform>("UiTransform"),
                    worked::<MaterialNode<crate::glass::Glass>>("Glass"),
                ),
            );
            // Hints fade and arms rest.
            g.frames(600);
            g.app.world_mut().resource_mut::<Work>().0.clear();
            g.frames(60);
            let w = &g.app.world().resource::<Work>().0;
            // The readout counts the seconds of whatever is going on.
            let most = telemetry as usize * 2;
            assert!(w.values().all(|n| *n <= most), "telemetry {telemetry}: in 60 pictures {w:?}");
        }
    }

    #[test]
    fn labels_never_cover_each_other() {
        let mut rng = shared::rng::Rng::new(3);
        let mut placed: Vec<Rect> = Vec::new();
        for _ in 0..40 {
            let at = Vec2::new(rng.range(0.0, 400.0), rng.range(0.0, 200.0));
            let r = make_room(&placed, Rect::from_center_half_size(at, Vec2::new(rng.range(30.0, 90.0), 14.0)));
            assert!(placed.iter().all(|p| p.intersect(r).is_empty()));
            placed.push(r);
        }
        // Nothing in the way: stays put.
        let free = Rect::new(900.0, 0.0, 950.0, 20.0);
        assert_eq!(make_room(&placed, free), free);
    }

    /// Numbers change their width every frame; the line must never break for it.
    #[test]
    fn short_lines_stay_on_one_line() {
        use bevy::text::TextLayoutInfo;
        for size in [UVec2::new(1600, 900), UVec2::new(1920, 1080), UVec2::new(2560, 1440)] {
            let mut g = crate::harness::Game::sized(size);
            g.frames(3);
            for i in 0..60 {
                let ms = 31.0 + i as f32 * 3.7;
                g.app.world_mut().resource_mut::<Feed>().boost = Some((Boost { ms, height: ms * 0.1, grade: BoostGrade::Crisp }, 0.0));
                g.frames(1);
                let all: Vec<(String, f32, f32)> = g.app.world_mut().query::<(&Text, &TextLayoutInfo, &ComputedNode, &Item)>().iter(g.app.world()).filter(|t| !t.0.0.is_empty()).map(|(t, l, n, _)| (t.0.clone(), l.size.y, n.content_box().height())).collect();
                assert!(all.iter().any(|t| t.0.starts_with("WCB ")));
                for (t, drawn, room) in all {
                    assert!(drawn <= room * 1.3 + 1.0 || room == 0.0, "\"{t}\" takes {drawn} of {room} at {size}");
                }
            }
        }
    }

    /// Letters have no shadows to smear over a bright sky, so whatever can be read stands
    /// on slate: its own, or that of the panel it is in.
    #[test]
    fn every_word_stands_on_slate() {
        let mut g = crate::harness::Game::playing();
        g.frames(5);
        {
            let w = g.app.world_mut();
            let mut feed = w.resource_mut::<Feed>();
            feed.boost = Some((Boost { ms: 61.0, height: 6.1, grade: BoostGrade::Crisp }, 0.0));
            feed.moves = vec![(Trick::Wcb, 0.3), (Trick::WallKick, 0.2)];
        }
        g.frames(2);
        let w = g.app.world_mut();
        assert_eq!(w.query::<&TextShadow>().iter(w).count(), 0);
        let mut seen = 0;
        for (e, t, c, v) in w.query::<(Entity, &Text, &TextColor, &InheritedVisibility)>().iter(w) {
            if t.0.is_empty() || c.0.alpha() < 0.3 || !v.get() {
                continue;
            }
            let mut at = Some(e);
            let mut slate = 0.0f32;
            while let Some(e) = at {
                slate = slate.max(w.get::<BackgroundColor>(e).map_or(0.0, |b| b.0.alpha()));
                // Or on glass, which is always dark.
                slate = slate.max(w.get::<MaterialNode<crate::glass::Glass>>(e).map_or(0.0, |_| 1.0));
                at = w.get::<ChildOf>(e).map(|p| p.parent());
            }
            assert!(slate > 0.6 * c.0.alpha(), "\"{}\" stands on {slate}", t.0);
            seen += 1;
        }
        assert!(seen > 12, "{seen}");
    }

    #[test]
    fn move_feed_is_debug_only_small_bottom_left_and_translucent() {
        let mut g = crate::harness::Game::playing();
        g.frames(5);
        {
            let w = g.app.world_mut();
            w.resource_mut::<Feed>().moves = vec![(Trick::EdgeJump, 0.2), (Trick::WallrunDash, 0.1)];
        }
        g.frames(2);
        // Normal gameplay (telemetry OFF): MoveFeed container is hidden.
        let hidden = {
            let w = g.app.world_mut();
            let mut q = w.query::<(&Item, &Visibility)>();
            q.iter(w).find(|(i, _)| **i == Item::MoveFeed).map(|(_, v)| *v).unwrap()
        };
        assert_eq!(hidden, Visibility::Hidden, "Move Feed must be hidden when telemetry is OFF");

        // Debug Telemetry ON (`=`): visible in bottom-left, scaled down (~16px), translucent (~0.45-0.55).
        g.app.world_mut().resource_mut::<crate::settings::Settings>().gameplay.telemetry = true;
        g.frames(2);
        let w = g.app.world_mut();
        let (vis, left, bottom) = {
            let mut q = w.query::<(&Item, &Visibility, &Node)>();
            q.iter(w).find(|(i, _, _)| **i == Item::MoveFeed).map(|(_, v, n)| (*v, n.left, n.bottom)).unwrap()
        };
        assert_eq!(vis, Visibility::Inherited, "Move Feed must show when telemetry is ON");
        assert_eq!((left, bottom), (px(28), px(22)), "Move Feed must sit in bottom-left corner");
        let (font_px, text_alpha, bg_alpha) = {
            let mut q = w.query::<(&Item, &TextFont, &TextColor, &BackgroundColor)>();
            q.iter(w)
                .find(|(i, _, _, _)| **i == Item::Feed(0))
                .map(|(_, f, c, b)| (match f.font_size { FontSize::Px(p) => p, _ => 0.0 }, c.0.alpha(), b.0.alpha()))
                .unwrap()
        };
        assert!((15.0..=17.5).contains(&font_px), "scaled down font: {font_px}");
        assert!((0.40..=0.58).contains(&text_alpha), "translucent text alpha: {text_alpha}");
        assert!((0.35..=0.55).contains(&bg_alpha), "translucent panel alpha: {bg_alpha}");
    }

    #[test]
    fn reborn_hud_and_loadout_have_zero_legacy_bleed() {
        let mut g = crate::harness::Game::playing();
        {
            let city = shared::city::City::generate_mode(shared::DEFAULT_SEED, shared::GameMode::Reborn);
            g.app.insert_resource(CityRes::new(city));
            g.app.world_mut().resource_mut::<crate::settings::Settings>().gameplay.mode = shared::GameMode::Reborn;
            g.app.world_mut().resource_mut::<crate::settings::Settings>().gameplay.telemetry = true;
            // Equip crazy Legacy items in profile to prove Reborn ignores them 100%.
            g.app.world_mut().resource_mut::<Profile>().data.loadout = shared::loadout::Loadout {
                glove: shared::loadout::Glove::Adaptive,
                left: LeftGear::MagRail,
                back: BackGear::Wingsuit,
                leg: LegGear::Impact,
                hip: HipGear::Can,
                ..Default::default()
            };
        }
        g.frames(4);
        let forbidden = [
            "Adaptive Glove",
            "Mag Rail",
            "Apex Wingsuit",
            "Impact Boots",
            "Energy Can",
            "WC / WR power",
            "Downshift",
            "VAULT: SPEED",
            "VAULT: MONKEY",
            "WCB",
            "Gear & Gloves",
        ];
        let hud_texts: Vec<String> = g.texts().into_iter().map(|t| t.1).collect();
        assert!(hud_texts.iter().any(|t| t.contains("Grappler")), "expected Reborn Grappler on HUD: {hud_texts:?}");
        assert!(hud_texts.iter().any(|t| t.contains("Reborn Kit")), "expected Reborn Kit on HUD: {hud_texts:?}");
        assert!(hud_texts.iter().any(|t| t.contains("SHIFT DASH")), "expected Shift Dash on HUD: {hud_texts:?}");
        for bad in forbidden {
            assert!(!hud_texts.iter().any(|t| t.contains(bad)), "Legacy string leaked into Reborn HUD: '{bad}' in {hud_texts:?}");
        }

        // Open Reborn Kit (`Tab` Loadout screen) and verify zero Legacy strings there too!
        g.app.world_mut().resource_mut::<Menu>().open(Page::Loadout);
        g.frames(4);
        let kit_texts: Vec<String> = g.texts().into_iter().map(|t| t.1).collect();
        assert!(kit_texts.iter().any(|t| t.contains("REBORN KIT")), "expected REBORN KIT title: {kit_texts:?}");
        for bad in forbidden {
            assert!(!kit_texts.iter().any(|t| t.contains(bad)), "Legacy string leaked into Reborn Kit: '{bad}' in {kit_texts:?}");
        }
    }
}
