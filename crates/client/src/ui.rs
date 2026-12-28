//! What every panel, bar and line of text on the screen is made of.
//!
//! One dark slate that lets a little of the city through, one hairline round it, one kind
//! of bar. Letters have no shadows: whatever is written stands on slate, and is as easy to
//! read before a white wall in the sun as at night. Cyan is for what is ready, orange for
//! what is chosen or under way.

use bevy::prelude::*;

/// Behind words on the city, and behind whole pages.
pub const SLATE: Color = Color::srgba(0.030, 0.042, 0.058, 0.74);
pub const PAGE: Color = Color::srgba(0.026, 0.036, 0.050, 0.90);
/// Round panels and between their parts.
pub const HAIR: Color = Color::srgba(0.72, 0.84, 1.0, 0.17);
/// The empty part of a bar.
pub const WELL: Color = Color::srgba(0.80, 0.90, 1.0, 0.13);
/// Something to press, at rest and under the pointer.
pub const GLASS: Color = Color::srgba(0.80, 0.90, 1.0, 0.070);
pub const HOT: Color = Color::srgba(0.80, 0.90, 1.0, 0.16);

pub const ORANGE: Color = Color::srgb(1.0, 0.45, 0.12);
pub const CYAN: Color = Color::srgb(0.30, 0.88, 0.98);
/// Letters: what matters, what explains, and what only names.
pub const PALE: Color = Color::srgb(0.95, 0.97, 1.0);
pub const DIM: Color = Color::srgba(0.84, 0.90, 0.97, 0.86);
/// How things stand: well, not well, badly.
pub const GREEN: Color = Color::srgb(0.40, 1.0, 0.55);
pub const AMBER: Color = Color::srgb(1.0, 0.78, 0.25);
pub const RED: Color = Color::srgb(1.0, 0.38, 0.30);
pub const FAINT: Color = Color::srgba(0.78, 0.86, 0.95, 0.62);

pub const ROUND: f32 = 9.0;

/// A panel, its parts one below the other.
pub fn panel(across: f32, down: f32, gap: f32) -> (Node, BackgroundColor, BorderColor) {
    (
        Node { padding: UiRect::axes(px(across), px(down)), flex_direction: FlexDirection::Column, row_gap: px(gap), border: UiRect::all(px(1)), border_radius: BorderRadius::all(px(ROUND)), ..default() },
        BackgroundColor(SLATE),
        BorderColor::all(HAIR),
    )
}

/// The same around a single line that comes and goes: clear until something is said.
pub fn chip(across: f32, down: f32) -> (Node, BackgroundColor) {
    (Node { padding: UiRect::axes(px(across), px(down)), border_radius: BorderRadius::all(px(ROUND - 2.0)), ..default() }, BackgroundColor(Color::NONE))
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
