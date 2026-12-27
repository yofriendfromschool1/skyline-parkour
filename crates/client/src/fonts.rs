//! Keeps the fonts in use from being loaded again and again.
//!
//! Bevy lets go of a system font file two frames after text last needed it. When it is
//! needed again it is read again and counts as a new font, and every size of it gets a
//! new atlas: a megabyte on the graphics card each, while the atlases of the font it was
//! before stay for good. A few minutes of menus were enough to fill a card. Holding on to
//! each file that text has used is a few hundred kilobytes, once.

use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::text::{ComputedTextBlock, FontAtlasSet, FontCx};
use std::any::Any;

#[derive(Default)]
pub struct Held(HashMap<u64, Box<dyn Any + Send + Sync>>);

/// Hold every font file that text on screen is made with.
pub fn hold(mut held: Local<Held>, texts: Query<&ComputedTextBlock, Changed<ComputedTextBlock>>, mut cx: ResMut<FontCx>, mut shared: Local<bool>) {
    if !*shared {
        // Only a shared cache looks for a file somebody still holds before reading it anew.
        cx.source_cache.make_shared();
        *shared = true;
    }
    for t in &texts {
        for run in t.buffer().lines().flat_map(|l| l.runs()) {
            let file = &run.font().data;
            held.0.entry(file.id()).or_insert_with(|| Box::new(file.clone()));
        }
    }
}

/// Text of another size needs other atlases. After a change of window size nobody needs
/// the ones for the old size, so all go and what is on screen makes its own again.
pub fn resize(scale: Res<UiScale>, mut last: Local<f32>, mut atlases: ResMut<FontAtlasSet>, mut fonts: Query<&mut TextFont>) {
    if *last == scale.0 {
        return;
    }
    if *last != 0.0 {
        atlases.clear();
        fonts.iter_mut().for_each(|mut f| f.set_changed());
    }
    *last = scale.0;
}
