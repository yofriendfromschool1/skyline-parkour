//! What every panel, bar and line of text on the screen is made of.
//!
//! Smoked glass with one bright pixel round it (see `glass.rs`), one kind of bar, one kind
//! of key cap. Letters have no shadows and no grey veil: whatever is written stands on
//! glass that is always dark, and is as easy to read before a white wall in the sun as at
//! night. Cyan is for what is ready, orange for what is chosen or under way. Whatever
//! changes its colour glides there, and a page rises into view.

use crate::glass::{self, Glass, Rising};
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::text::{LetterSpacing, LineBreak};

/// Behind words that come and go over the city.
pub const SLATE: Color = Color::srgba(0.045, 0.058, 0.076, 0.84);
/// Round what can be pressed, and between the parts of a panel.
pub const HAIR: Color = Color::srgba(0.78, 0.88, 1.0, 0.15);
/// The empty part of a bar.
pub const WELL: Color = Color::srgba(0.80, 0.90, 1.0, 0.16);
/// Something to press, at rest and under the pointer, and the same not there at all.
pub const GLASS: Color = Color::srgba(0.80, 0.90, 1.0, 0.060);
pub const HOT: Color = Color::srgba(0.80, 0.90, 1.0, 0.17);
pub const CLEAR: Color = Color::srgba(0.80, 0.90, 1.0, 0.0);

pub const ORANGE: Color = Color::srgb(1.0, 0.45, 0.12);
pub const CYAN: Color = Color::srgb(0.36, 0.90, 1.0);
/// Futuristic sci-fi REBORN palette (obsidian-glass, luminous cyan, Runner's Vision crimson).
pub const REBORN_CYAN: Color = Color::srgb(0.14, 0.90, 1.0);
pub const REBORN_CRIMSON: Color = Color::srgb(0.98, 0.18, 0.24);
pub const REBORN_HAIR: Color = Color::srgba(0.20, 0.88, 1.0, 0.28);
pub const REBORN_ROUND: f32 = 3.0;
/// Letters: what matters, what explains, and what only names. All of them solid.
pub const PALE: Color = Color::srgb(0.97, 0.98, 1.0);
pub const DIM: Color = Color::srgb(0.81, 0.86, 0.92);
pub const FAINT: Color = Color::srgb(0.63, 0.70, 0.78);
/// How things stand: well, not well, badly.
pub const GREEN: Color = Color::srgb(0.42, 0.98, 0.58);
pub const AMBER: Color = Color::srgb(1.0, 0.80, 0.30);
pub const RED: Color = Color::srgb(1.0, 0.42, 0.34);

pub const ROUND: f32 = 12.0;
/// The same for what lies inside a panel.
pub const SNUG: f32 = 8.0;

pub const ONE_LINE: TextLayout = TextLayout { justify: Justify::Left, linebreak: LineBreak::NoWrap };

/// Small spaced capitals that name what stands below or beside them.
pub fn micro(size: f32, color: Color) -> impl Bundle {
    (crate::hud::text(size, 600, color), LetterSpacing::Px(size * 0.085), ONE_LINE, Pickable::IGNORE)
}

/// A panel on the running game, its parts one below the other.
pub fn panel(across: f32, down: f32, gap: f32) -> (Node, MaterialNode<Glass>) {
    (Node { padding: UiRect::axes(px(across), px(down)), flex_direction: FlexDirection::Column, row_gap: px(gap), border_radius: BorderRadius::all(px(ROUND)), ..default() }, MaterialNode(glass::HUD))
}

/// A card lying on a page, with the shadow it throws there.
pub fn card() -> (MaterialNode<Glass>, BoxShadow) {
    (MaterialNode(glass::CARD), BoxShadow::new(Color::srgba(0.0, 0.0, 0.0, 0.42), px(0), px(10), px(0), px(30)))
}

/// The same around a single line that comes and goes: clear until something is said.
pub fn chip(across: f32, down: f32) -> (Node, BackgroundColor) {
    (Node { padding: UiRect::axes(px(across), px(down)), border_radius: BorderRadius::all(px(SNUG)), ..default() }, BackgroundColor(Color::NONE))
}

/// A line right across a panel, or down between two parts of it.
pub fn rule(upright: bool) -> (Node, BackgroundColor) {
    let node = if upright { Node { width: px(1), align_self: AlignSelf::Stretch, ..default() } } else { Node { height: px(1), width: percent(100), ..default() } };
    (node, BackgroundColor(HAIR))
}

/// The groove of a bar, and what fills it.
pub fn groove(height: f32) -> (Node, BackgroundColor) {
    (Node { width: percent(100), height: px(height), border_radius: BorderRadius::MAX, ..default() }, BackgroundColor(WELL))
}

pub fn fill(c: Color) -> (Node, BackgroundColor) {
    (Node { width: percent(0), height: percent(100), border_radius: BorderRadius::MAX, ..default() }, BackgroundColor(c))
}

/// A key as it looks on a keyboard, for "press this".
pub fn key_cap(p: &mut ChildSpawnerCommands, name: &str, size: f32, ink: Color) {
    p.spawn((
        Node { min_width: px(size * 1.75), height: px(size * 1.62), padding: UiRect::axes(px(size * 0.5), px(0)), align_items: AlignItems::Center, justify_content: JustifyContent::Center, border: UiRect { bottom: px(2.5), ..UiRect::all(px(1)) }, border_radius: BorderRadius::all(px(5)), flex_shrink: 0.0, ..default() },
        BackgroundColor(Color::srgba(0.80, 0.90, 1.0, 0.085)),
        BorderColor::all(HAIR.with_alpha(0.30)),
        Pickable::IGNORE,
    ))
    .with_child((Text::new(name), ONE_LINE, crate::hud::text(size, 600, ink), Pickable::IGNORE));
}

/// A switch: the knob sits where the state is.
pub fn switch(p: &mut ChildSpawnerCommands, on: bool) {
    p.spawn((
        Node { width: px(44), height: px(24), padding: UiRect::all(px(3)), justify_content: if on { JustifyContent::FlexEnd } else { JustifyContent::FlexStart }, border: UiRect::all(px(1)), border_radius: BorderRadius::MAX, flex_shrink: 0.0, ..default() },
        BackgroundColor(if on { ORANGE } else { Color::srgba(0.80, 0.90, 1.0, 0.12) }),
        BorderColor::all(if on { Color::srgb(1.0, 0.62, 0.36) } else { HAIR.with_alpha(0.32) }),
        Pickable::IGNORE,
    ))
    .with_child((Node { width: px(16), height: px(16), border_radius: BorderRadius::MAX, ..default() }, BackgroundColor(if on { Color::WHITE } else { DIM }), Pickable::IGNORE));
}

/// A small tag with a dot of its colour: how hard, how far along.
pub fn tag(p: &mut ChildSpawnerCommands, word: &str, color: Color) {
    p.spawn((
        Node { height: px(24), padding: UiRect::axes(px(10), px(0)), column_gap: px(7), align_items: AlignItems::Center, border: UiRect::all(px(1)), border_radius: BorderRadius::MAX, flex_shrink: 0.0, ..default() },
        BackgroundColor(color.with_alpha(0.10)),
        BorderColor::all(color.with_alpha(0.38)),
        Pickable::IGNORE,
    ))
    .with_children(|p| {
        p.spawn((Node { width: px(6), height: px(6), border_radius: BorderRadius::MAX, ..default() }, BackgroundColor(color), Pickable::IGNORE));
        p.spawn((Text::new(word), micro(12.5, color.mix(&Color::WHITE, 0.25))));
    });
}

// --- motion -------------------------------------------------------------------------------

/// Colours something is on its way to: ground and edge.
#[derive(Component, Clone, Copy, PartialEq)]
pub struct Glide {
    pub back: Color,
    pub edge: Color,
}

impl Glide {
    /// Already there.
    pub fn at(back: Color, edge: Color) -> (Self, BackgroundColor, BorderColor) {
        (Self { back, edge }, BackgroundColor(back), BorderColor::all(edge))
    }
}

fn nearer(now: Color, want: Color, k: f32) -> Color {
    let (a, b) = (now.to_srgba().to_f32_array(), want.to_srgba().to_f32_array());
    if a.iter().zip(&b).all(|(a, b)| (a - b).abs() < 0.004) { want } else { Srgba::from_f32_array(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k)).into() }
}

pub fn glide(time: Res<Time<Real>>, mut q: Query<(&Glide, &mut BackgroundColor, &mut BorderColor)>) {
    let k = 1.0 - (-24.0 * time.delta_secs()).exp();
    for (g, mut back, mut edge) in &mut q {
        if back.0 != g.back {
            back.0 = nearer(back.0, g.back, k);
        }
        if edge.top != g.edge || edge.left != g.edge {
            *edge = BorderColor::all(nearer(edge.left, g.edge, k));
        }
    }
}

/// The root of a page, and where it comes from while it rises, pixels.
#[derive(Component)]
pub struct Leaf(pub Vec2);

/// What everything on a page looks like when it is all there, and what was last made of it.
#[derive(Default)]
pub struct Inks(HashMap<(Entity, u8), (Color, Color)>);

/// A page that was just opened comes up in a sixth of a second: glass, letters and all.
#[allow(clippy::type_complexity)]
pub fn rise(
    time: Res<Time<Real>>,
    menu: Res<crate::menu::Menu>,
    mut rising: ResMut<Rising>,
    mut was: Local<crate::menu::Page>,
    mut inks: Local<Inks>,
    mut roots: Query<(Entity, &Leaf, &mut UiTransform)>,
    kids: Query<&Children>,
    mut parts: Query<(Option<&mut TextColor>, Option<&mut ImageNode>, Option<&mut BackgroundColor>, Option<&mut BorderColor>)>,
) {
    if *was != menu.page {
        *was = menu.page;
        rising.0 = 0.0;
        inks.0.clear();
    } else if rising.0 >= 1.0 {
        return;
    }
    // The first frame of a page can be a long one, for it is built in it.
    let t = (rising.0 + time.delta_secs().min(0.034) / 0.17).min(1.0);
    rising.0 = t;
    let k = 1.0 - (1.0 - t).powi(3);
    for (root, leaf, mut at) in &mut roots {
        at.translation = Val2::px(leaf.0.x * (1.0 - k), leaf.0.y * (1.0 - k));
        for e in std::iter::once(root).chain(kids.iter_descendants(root)) {
            let Ok((ink, image, back, edge)) = parts.get_mut(e) else { continue };
            let mut dim = |slot: u8, now: Color| {
                let whole = match inks.0.get(&(e, slot)) {
                    // Untouched since: still what it was.
                    Some((whole, last)) if *last == now => *whole,
                    _ => now,
                };
                let next = if t >= 1.0 { whole } else { whole.with_alpha(whole.alpha() * k) };
                inks.0.insert((e, slot), (whole, next));
                next
            };
            if let Some(mut c) = ink {
                c.0 = dim(0, c.0);
            }
            if let Some(mut i) = image {
                i.color = dim(1, i.color);
            }
            if let Some(mut b) = back {
                b.0 = dim(2, b.0);
            }
            if let Some(mut b) = edge {
                let next = dim(3, b.left);
                *b = BorderColor::all(next);
            }
        }
    }
    if t >= 1.0 {
        inks.0.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness::Game;
    use crate::menu::Page;

    #[test]
    fn colours_arrive_and_stay() {
        let mut c = CLEAR;
        for _ in 0..60 {
            c = nearer(c, ORANGE, 0.3);
        }
        assert_eq!(c, ORANGE);
    }

    #[test]
    fn a_page_rises_and_is_then_exactly_what_it_should_be() {
        let mut g = Game::playing();
        g.tap(KeyCode::Escape);
        assert_eq!(g.page(), Page::Pause);
        let alphas = |g: &mut Game| {
            let root = g.app.world_mut().query_filtered::<Entity, With<Leaf>>().single(g.app.world()).unwrap();
            let mut q = g.app.world_mut().query::<(&TextColor, &ChildOf)>();
            let up = |g: &Game, mut e: Entity| {
                while let Some(p) = g.app.world().get::<ChildOf>(e) {
                    e = p.parent();
                }
                e == root
            };
            q.iter(g.app.world()).filter(|t| up(g, t.1.parent())).map(|t| t.0.0.alpha()).collect::<Vec<f32>>()
        };
        let first = alphas(&mut g);
        assert!(!first.is_empty() && first.iter().all(|a| *a < 0.95), "{first:?}");
        g.frames(40);
        assert!(alphas(&mut g).iter().all(|a| *a > 0.99));
        assert_eq!(g.app.world().resource::<Rising>().0, 1.0);
    }
}
